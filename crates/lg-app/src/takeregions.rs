//! Take regions on the take lanes (Logic's "Edit take regions", "Move take folders and take
//! regions"): each lane draws its take regions; with Quick Swipe Comping off (or, with
//! Settings ▸ General ▸ Editing ▸ Quick Swipe and Take Editing click zones on, in a take's
//! upper half) the Pointer moves them (within the lane, to another lane, onto the folder), trims
//! their start or end at the lower corners and moves the border between two that meet at the
//! upper corners (Junction); the Scissors split them (Option: repeated cuts). Option-clicking a
//! take's header with Quick Swipe Comping off plays it (preview). The model is lg-core's
//! `takelanes`; the folders are kept with the project here.

use egui::{pos2, Color32, Rect, Stroke};
use lg_core::takelanes::Drop;
use lg_core::takes::{Active, TakeFolder};

use crate::app::App;
use crate::edit::Tool;

pub const COMMANDS: &[&str] = &["Slice at Comp Section Borders"];

/// A take region being dragged: folder, lane, region (in `lane()`), what, press tick, the
/// folder before.
#[derive(Clone)]
pub struct TakeDrag {
    fi: usize,
    k: usize,
    i: usize,
    what: What,
    from: f32,
    before: TakeFolder,
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum What {
    Move,
    Start,
    End,
    /// The border after region `i` (its right end meets the next one).
    Junction,
}

/// Ticks a..b as frames of the folder's audio (its first take's file rate).
pub fn frames_for(app: &App, f: &TakeFolder) -> impl Fn(u32, u32) -> u32 + use<> {
    let map = app.project.as_ref().map_or_else(|| lg_core::timeline::Map::tempo(120.0), lg_core::timeline::Map::of);
    let rate = f.takes.iter().find_map(|t| t.audio.as_ref()).map_or(crate::audio::rate(), |a| crate::takes::file_rate(&a.file)) as f64;
    move |a, b| ((map.secs_at(b as f64) - map.secs_at(a as f64)) * rate).round().max(0.0) as u32
}

/// An edit of folder `fi` with the frames of its audio: one undo step, its pieces made again.
pub fn edit_folder(app: &mut App, fi: usize, what: &str, op: impl FnOnce(&mut TakeFolder, &dyn Fn(u32, u32) -> u32) -> bool) -> bool {
    let Some(f) = app.project.as_ref().and_then(|p| p.takes.get(fi)).cloned() else { return false };
    let fr = frames_for(app, &f);
    let mut nf = f;
    if !op(&mut nf, &fr) {
        return false;
    }
    crate::audioedit::checkpoint(app, what);
    crate::takes::clear_pieces(app, fi);
    if let Some(x) = app.project.as_mut().and_then(|p| p.takes.get_mut(fi)) {
        *x = nf;
    }
    crate::takes::sync(app, fi);
    app.after_edit();
    true
}

pub fn command(app: &mut App, fi: usize, name: &str) -> bool {
    match name {
        "Slice at Comp Section Borders" => {
            edit_folder(app, fi, "Slice at Comp Section Borders", |f, fr| f.slice_at_comp_borders(fr));
        }
        _ => return false,
    }
    true
}

/// Take edits act here (Quick Swipe Comping off, or the click zones' upper half; MIDI folders
/// always: Quick Swipe Comping is for audio takes).
pub fn editing(app: &App, f: &TakeFolder, tr: Rect, y: f32) -> bool {
    let qs = app.rec.takes.quick_swipe && !f.is_midi();
    !qs || (app.logic_settings.on(crate::settings8::SWIPE_ZONES) && y < tr.center().y)
}

/// Comp edits and swipes act here (with the click zones: the lower half).
pub fn comping(app: &App, f: &TakeFolder, tr: Rect, y: f32) -> bool {
    !editing(app, f, tr, y)
}

/// Lane `k`'s take regions drawn in `row` (dim; what plays is drawn bright by the caller), the
/// picked one outlined. Their rects.
pub fn draw(app: &App, p: &egui::Painter, f: &TakeFolder, fi: usize, k: usize, row: Rect, x: &dyn Fn(f32) -> f32, body: Color32) -> Vec<(Rect, lg_core::Region)> {
    let mut out = Vec::new();
    for (i, r) in f.lane(k).into_iter().enumerate() {
        let rr = Rect::from_min_max(pos2(x(r.start.max(f.start) as f32), row.min.y + 2.0), pos2(x((r.start + r.length).min(f.end()) as f32), row.max.y - 2.0));
        if rr.width() <= 0.0 {
            continue;
        }
        p.rect_filled(rr, 3.0, body.gamma_multiply(0.28));
        if app.rec.takes.picked == Some((fi, k, i)) {
            p.rect_stroke(rr, 3.0, Stroke::new(1.5, Color32::WHITE), egui::StrokeKind::Inside);
        }
        out.push((rr, r));
    }
    // (borders between take regions that meet)
    for w in out.windows(2) {
        if (w[0].0.max.x - w[1].0.min.x).abs() < 0.5 {
            p.vline(w[1].0.min.x, row.min.y + 2.0..=row.max.y - 2.0, Stroke::new(1.0, Color32::from_black_alpha(140)));
        }
    }
    out
}

/// What a press at `pp` on lane `k`'s take regions `regs` grabs.
fn grab(regs: &[(Rect, lg_core::Region)], pp: egui::Pos2) -> Option<(usize, What)> {
    const E: f32 = 5.0;
    let i = regs.iter().position(|(r, _)| pp.x >= r.min.x - E && pp.x <= r.max.x + E && r.contains(pos2(pp.x.clamp(r.min.x, r.max.x), pp.y)))?;
    let (r, g) = &regs[i];
    let upper = pp.y < r.center().y;
    let meets_next = regs.get(i + 1).is_some_and(|n| n.1.start == g.start + g.length);
    let meets_prev = i > 0 && regs[i - 1].1.start + regs[i - 1].1.length == g.start;
    if (pp.x - r.max.x).abs() < E {
        // (the next one's left edge right here: the one on the side the pointer is on)
        return Some(if upper && meets_next { (i, What::Junction) } else { (i, What::End) });
    }
    if (pp.x - r.min.x).abs() < E {
        return Some(if upper && meets_prev { (i - 1, What::Junction) } else { (i, What::Start) });
    }
    Some((i, What::Move))
}

/// Input on lane `k` of folder `fi` (its response `resp`, its rect `tr`, its take regions
/// `regs`, the lanes' top `area_top`): true when take editing took it (the comp edits and
/// swipes then leave it alone).
#[allow(clippy::too_many_arguments)]
pub fn input(app: &mut App, ui: &egui::Ui, resp: &egui::Response, fi: usize, f: &TakeFolder, k: usize, tr: Rect, regs: &[(Rect, lg_core::Region)], area_top: f32, x: &dyn Fn(f32) -> f32, to_tick: &dyn Fn(f32) -> f32) -> bool {
    let (alt, cmd) = ui.input(|i| (i.modifiers.alt, i.modifiers.command));
    let tool = if cmd { app.cmd_tool } else { app.tool };
    let bar = app.bar_ticks() as f32;
    let beat = bar / app.project.as_ref().map_or(4, |p| p.signature.0.max(1) as u32) as f32;
    let snap_on = app.rec.takes.snap;
    let snap = move |t: f32| if snap_on { ((t / beat).round() * beat).max(0.0) } else { t.max(0.0) };
    if resp.clicked() {
        let pp = resp.interact_pointer_pos().unwrap_or(tr.center());
        if tool == Tool::Scissors {
            let at = snap(to_tick(pp.x)) as u32;
            edit_folder(app, fi, "Cut Take Region", |f, fr| f.cut_take(k, at, alt, fr));
            return true;
        }
        if tool == Tool::Pointer && editing(app, f, tr, pp.y) {
            if alt && pp.y < tr.min.y + 12.0 {
                // (Option-click on the take's header: it plays — preview)
                crate::takes::folder_cmd_select(app, fi, Active::Take(k));
            } else {
                app.rec.takes.picked = grab(regs, pp).map(|(i, _)| (fi, k, i));
                app.rec.takes.focus = Some(fi);
            }
            return true;
        }
        return false;
    }
    let press = ui.input(|i| i.pointer.press_origin());
    if resp.drag_started() && tool == Tool::Pointer {
        let Some(pp) = press.filter(|pp| editing(app, f, tr, pp.y)) else { return false };
        let Some((i, what)) = grab(regs, pp) else { return false };
        crate::audioedit::checkpoint(app, if what == What::Move { "Move Take Region" } else { "Resize Take Region" });
        app.rec.takes.take_drag = Some(TakeDrag { fi, k, i, what, from: to_tick(pp.x), before: f.clone() });
        app.rec.takes.picked = Some((fi, k, i));
        return true;
    }
    let Some(d) = app.rec.takes.take_drag.clone().filter(|d| d.fi == fi && d.k == k) else { return false };
    let pp = resp.interact_pointer_pos().or(ui.input(|i| i.pointer.hover_pos())).unwrap_or(tr.center());
    let at = snap(to_tick(pp.x));
    let fr = frames_for(app, &d.before);
    if d.what != What::Move && resp.dragged() {
        let mut nf = d.before.clone();
        match d.what {
            What::Start => nf.trim_take(k, d.i, true, at as u32, &fr),
            What::End => nf.trim_take(k, d.i, false, at as u32, &fr),
            _ => nf.junction(k, d.i, at as u32, &fr),
        };
        if let Some(x) = app.project.as_mut().and_then(|p| p.takes.get_mut(fi)) {
            *x = nf;
        }
    }
    let delta = (snap(to_tick(pp.x)) - snap(d.from)) as i64;
    let dest = if pp.y < area_top { Drop::Folder } else { Drop::Lane(((pp.y - area_top) / crate::takes::TAKE_H).max(0.0) as usize) };
    if d.what == What::Move && resp.dragged() {
        // (the region where it would land)
        if let Some((r, g)) = regs.get(d.i) {
            let y = match dest {
                Drop::Folder => area_top - crate::takes::TAKE_H + 2.0,
                Drop::Lane(j) => area_top + j.min(d.before.takes.len() - 1) as f32 * crate::takes::TAKE_H + 2.0,
            };
            let x0 = x((g.start as i64 + delta).max(0) as f32);
            let ghost = Rect::from_min_size(pos2(x0, y), egui::vec2(r.width(), r.height()));
            let lp = ui.ctx().layer_painter(egui::LayerId::new(egui::Order::Tooltip, ui.id().with("take-ghost")));
            lp.rect_stroke(ghost, 3.0, Stroke::new(1.5, Color32::WHITE), egui::StrokeKind::Inside);
        }
    }
    if resp.drag_stopped() {
        app.rec.takes.take_drag = None;
        if d.what == What::Move {
            let mut nf = d.before.clone();
            if delta != 0 || dest != Drop::Lane(k) {
                let landed = nf.move_take(k, d.i, delta, dest, &fr);
                crate::takes::clear_pieces(app, fi);
                if let Some(x) = app.project.as_mut().and_then(|p| p.takes.get_mut(fi)) {
                    *x = nf.clone();
                }
                app.rec.takes.picked = landed.and_then(|j| nf.take_region_at(j, (regs.get(d.i).map_or(0, |r| r.1.start) as i64 + delta).max(0) as u32).map(|i| (fi, j, i)));
            }
        }
        crate::takes::sync(app, fi);
        app.after_edit();
    }
    true
}

// ---------------------------------------------------------------------------------------------
// kept with the project

const KEY: &str = "State / Takes / Folders";

/// The project saved: its take folders with it (each line tab-separated, as one value).
pub fn store(app: &mut App) {
    let text = app.project.as_ref().map(|p| lg_core::takelanes::to_text(&p.takes)).unwrap_or_default();
    if text.is_empty() {
        app.proj.0.remove(KEY);
    } else {
        app.proj.0.insert(KEY.into(), text.replace('\n', "\u{1e}"));
    }
}

/// A project opened: its take folders again (their pieces are the regions it saved).
pub fn after_open(app: &mut App) {
    let Some(text) = app.proj.0.get(KEY).cloned() else { return };
    let mut fs = lg_core::takelanes::from_text(&text.replace('\u{1e}', "\n"));
    let Some(p) = app.project.as_mut() else { return };
    let n = p.tracks.len();
    fs.retain(|f| f.track < n);
    if p.takes.is_empty() {
        p.takes = fs;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app_with_audio_folder() -> App {
        let mut app = crate::tm::test_app();
        let p = app.project.as_mut().unwrap();
        p.tracks.truncate(0);
        p.tracks.push(lg_core::Track::new("Vox", lg_core::TrackKind::Audio));
        let r = |file: &str| lg_core::Region { name: String::new(), start: 0, length: 3840, notes: Vec::new(), audio: Some(lg_core::project::AudioRef { file: file.into(), seconds: 8.0 }), muted: false, source: None, origin: None, props: Default::default(), ext: Default::default() };
        let mut f = TakeFolder::new(0, "Vox", r("/nowhere/t1.wav"));
        f.add_take(r("/nowhere/t2.wav"));
        p.takes = vec![f];
        crate::takes::sync(&mut app, 0);
        app.after_edit();
        app
    }

    #[test]
    fn a_cut_take_plays_its_right_part_from_later_in_the_file() {
        let mut app = app_with_audio_folder();
        assert!(edit_folder(&mut app, 0, "Cut Take Region", |f, fr| f.cut_take(1, 1920, false, fr)));
        let p = app.project.as_ref().unwrap();
        assert_eq!(p.takes[0].lane(1).len(), 2);
        // two pieces now play on the track, the second offset into the file
        assert_eq!(p.tracks[0].regions.len(), 2);
        let i = p.tracks[0].regions.iter().position(|r| r.start == 1920).unwrap();
        assert!(crate::audioedit::extras(&app, 0, i).offset > 0);
        app.undo();
        assert_eq!(app.project.as_ref().unwrap().takes[0].lane(1).len(), 1);
        app.project.as_mut().unwrap().takes[0].swipe(0, 960, 1920);
        assert!(command(&mut app, 0, "Slice at Comp Section Borders"));
        assert_eq!(app.project.as_ref().unwrap().takes[0].lane(0).len(), 3);
    }

    #[test]
    fn folders_are_kept_with_the_project() {
        let mut app = app_with_audio_folder();
        edit_folder(&mut app, 0, "Cut Take Region", |f, fr| f.cut_take(0, 960, true, fr));
        store(&mut app);
        let before = app.project.as_ref().unwrap().takes[0].lane(0).len();
        app.project.as_mut().unwrap().takes.clear();
        after_open(&mut app);
        let p = app.project.as_ref().unwrap();
        assert_eq!(p.takes.len(), 1);
        assert_eq!(p.takes[0].lane(0).len(), before);
        assert_eq!(before, 4);
    }

    #[test]
    fn take_editing_zones() {
        let mut app = app_with_audio_folder();
        let f = app.project.as_ref().unwrap().takes[0].clone();
        let tr = Rect::from_min_max(pos2(0.0, 0.0), pos2(100.0, 30.0));
        app.rec.takes.quick_swipe = true;
        assert!(!editing(&app, &f, tr, 5.0));
        app.logic_settings.0.insert(crate::settings8::SWIPE_ZONES.into(), "1".into());
        assert!(editing(&app, &f, tr, 5.0) && comping(&app, &f, tr, 25.0));
        app.rec.takes.quick_swipe = false;
        assert!(editing(&app, &f, tr, 25.0));
    }
}
