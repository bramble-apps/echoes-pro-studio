//! Mixer: Multi Output instruments (Instrument slot ▸ Multi Output, the Add / Delete buttons
//! that make an aux for the next output pair), View ▸ Other Tracks, Hide / Show Legend, the
//! questions asked when strips are deleted, and which plug-ins an output strip's inserts take.
//!
//! Outputs 1-2 of a multi-output instrument play on its own strip; outputs 3-4, 5-6 ... are
//! rendered apart by the instrument (Ultrabeat: each sound's Output menu; `Instrument::
//! extra_outputs`) and the engine adds them to the buses of the auxes made for them (audio.rs).

use std::collections::{BTreeMap, BTreeSet};

use egui::{pos2, vec2, Align2, Rect, Sense};

use crate::app::App;
use crate::mixer::AUX;
use crate::mixstate::{self, VCA};

/// Commands this file runs (mixer View menu, key commands).
pub const COMMANDS: &[&str] = &["Show/Hide Other Tracks", "Other Tracks", "Hide Legend", "Show Legend"];

/// Ultrabeat has outputs 3-4 … 15-16 per sound; the others render one stereo pair.
const MAX_EXTRA: usize = 7;
/// The label column's width.
pub const LEGEND_W: f32 = 62.0;

/// What Mixer Undo restores: the multi-output instruments and the buses their extra outputs
/// feed (index 0: outputs 3-4).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Routing {
    pub on: BTreeSet<usize>,
    pub added: BTreeMap<usize, Vec<usize>>,
}

/// A question waiting for the user (deleting strips).
#[derive(Clone, Debug, PartialEq)]
pub struct Prompt {
    pub strips: Vec<usize>,
    /// Strips (not in the selection) feeding the aux being deleted; empty: the question is
    /// about tracks.
    pub feeders: Vec<usize>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Choice {
    /// Delete the tracks, also the ones with content (or the feeding strips too).
    All,
    /// Only empty tracks (the aux alone).
    EmptyOnly,
    /// Keep the tracks, unassigned from the deleted strips (cancel).
    Keep,
}

#[derive(Clone, Debug, Default)]
pub struct State {
    pub routing: Routing,
    pub other_tracks: bool,
    pub hide_legend: bool,
    pub prompt: Option<Prompt>,
    /// This frame's rows of the first strip drawn (y, legend label).
    pub rows: Vec<(f32, &'static str)>,
}

/// Instruments that can render several outputs.
pub fn supports(instrument: &str) -> bool {
    instrument == "Ultrabeat"
}

fn instrument(app: &App, t: usize) -> &str {
    app.instrument_choice.get(&t).map(String::as_str).unwrap_or("")
}

/// Track `t` plays its instrument as Multi Output.
pub fn is_multi(app: &App, t: usize) -> bool {
    t < AUX && app.mix.multi.routing.on.contains(&t) && supports(instrument(app, t))
}

/// The instrument slot menu picked an instrument (Stereo or Multi Output).
pub fn picked(app: &mut App, t: usize, multi: bool) {
    let r = &mut app.mix.multi.routing;
    if multi {
        r.on.insert(t);
    } else {
        r.on.remove(&t);
        r.added.remove(&t);
    }
}

/// The engine's view: tracks with Multi Output and the buses of their extra outputs.
pub fn engine_map(app: &App) -> std::collections::HashMap<usize, Vec<usize>> {
    let r = &app.mix.multi.routing;
    r.on.iter().filter(|t| supports(instrument(app, **t))).map(|t| (*t, r.added.get(t).cloned().unwrap_or_default())).collect()
}

/// Add (+): a new aux, fed by the next output pair. Returns the aux's index.
pub fn add(app: &mut App, t: usize) -> Option<usize> {
    if !is_multi(app, t) || app.mix.multi.routing.added.get(&t).is_some_and(|v| v.len() >= MAX_EXTRA) {
        return None;
    }
    mixstate::checkpoint(app, "Add Multi-Output Aux");
    let k = mixstate::new_aux(app, None);
    let bus = app.auxes[k].bus;
    app.auxes[k].name = format!("{} {}", instrument(app, t).to_string(), app.mix.multi.routing.added.get(&t).map_or(0, |v| v.len()) * 2 + 3);
    app.mix.multi.routing.added.entry(t).or_default().push(bus);
    app.load_engine();
    Some(k)
}

/// Delete (−): the last added aux goes (one undo step). Returns whether one did.
pub fn remove_last(app: &mut App, t: usize) -> bool {
    let Some(&bus) = app.mix.multi.routing.added.get(&t).and_then(|v| v.last()) else { return false };
    if let Some(k) = app.auxes.iter().position(|a| a.bus == bus) {
        mixstate::delete_strips(app, &[AUX + k]);
    } else {
        mixstate::checkpoint(app, "Delete Multi-Output Aux");
    }
    if let Some(v) = app.mix.multi.routing.added.get_mut(&t) {
        v.pop();
        if v.is_empty() {
            app.mix.multi.routing.added.remove(&t);
        }
    }
    app.load_engine();
    true
}

/// Tracks `gone` were deleted: later tracks' entries move up.
pub fn tracks_removed(app: &mut App, gone: &[usize]) {
    let shift = |t: usize| t - gone.iter().filter(|g| **g < t).count();
    let r = &mut app.mix.multi.routing;
    r.on = r.on.iter().filter(|t| !gone.contains(t)).map(|t| shift(*t)).collect();
    r.added = std::mem::take(&mut r.added).into_iter().filter(|(t, _)| !gone.contains(t)).map(|(t, v)| (shift(t), v)).collect();
}

/// The Add / Delete buttons below the output slot of a multi-output instrument strip.
/// Returns the y below them.
pub fn buttons(app: &mut App, ui: &mut egui::Ui, id: egui::Id, r: Rect, y: f32, t: usize) -> f32 {
    let has = app.mix.multi.routing.added.get(&t).is_some_and(|v| !v.is_empty());
    let full = r.width() - 16.0;
    let w = if has { (full - 4.0) / 2.0 } else { full };
    let mut x = r.min.x + 8.0;
    let mut hit = None;
    for (k, (label, tip, on)) in [("+", "Add: an aux for the next output pair", true), ("−", "Delete: the last added aux", has)].into_iter().enumerate() {
        if !on {
            continue;
        }
        let rect = Rect::from_min_size(pos2(x, y), vec2(w, 18.0));
        let resp = ui.interact(rect, id.with(("multi-btn", k)), Sense::click()).on_hover_text(tip);
        let fill = if resp.hovered() { crate::look::group_bg().gamma_multiply(1.4) } else { crate::look::group_bg() };
        ui.painter().rect_filled(rect, 4.0, fill);
        ui.painter().text(rect.center(), Align2::CENTER_CENTER, label, crate::look::regular(13.0), crate::look::text());
        if resp.clicked() {
            hit = Some(k);
        }
        x += w + 4.0;
    }
    match hit {
        Some(0) => {
            add(app, t);
        }
        Some(_) => {
            remove_last(app, t);
        }
        None => {}
    }
    y + 22.0
}

/// View ▸ Other Tracks: tracks not normally shown in the Mixer (hidden tracks).
pub fn other_tracks(app: &App) -> bool {
    app.mix.multi.other_tracks
}

pub fn legend_shown(app: &App) -> bool {
    !app.mix.multi.hide_legend
}

/// The Hide Legend menu item reads Show Legend while it is hidden.
pub fn menu_label(app: &App, label: &str) -> Option<String> {
    (label == "Hide Legend" && app.mix.multi.hide_legend).then(|| "Show Legend".to_string())
}

pub fn command(app: &mut App, name: &str) -> bool {
    match name {
        "Show/Hide Other Tracks" | "Other Tracks" => app.mix.multi.other_tracks = !app.mix.multi.other_tracks,
        "Hide Legend" | "Show Legend" => app.mix.multi.hide_legend = !app.mix.multi.hide_legend,
        _ => return false,
    }
    true
}

/// A strip draws the row `label` at `y`: the legend takes the first strip's rows.
/// Set while the first (leftmost) strip draws: the legend takes its rows only from it, so the labels
/// sit on one strip's row grid and never squash together.
pub static LEGEND_FROM: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub fn row(app: &mut App, label: &'static str, y: f32) {
    if !LEGEND_FROM.load(std::sync::atomic::Ordering::Relaxed) {
        return;
    }
    let rows = &mut app.mix.multi.rows;
    if !rows.iter().any(|(_, l)| *l == label) {
        rows.push((y, label));
    }
}

/// The legend labels to draw: those whose row is in the pane (a label scrolled above `top` is
/// hidden, not squeezed), at least 14 pt apart.
pub fn legend_rows(rows: &[(f32, &'static str)], top: f32) -> Vec<(f32, &'static str)> {
    let mut v: Vec<(f32, &'static str)> = rows.iter().copied().filter(|(y, _)| *y >= top).collect();
    v.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut out: Vec<(f32, &'static str)> = Vec::new();
    for r in v {
        if out.last().is_none_or(|l| r.0 - l.0 >= 14.0) {
            out.push(r);
        }
    }
    out
}

/// The legend column at the Mixer's left.
pub fn draw_legend(app: &App, ui: &egui::Ui, body: Rect) {
    // (clipped to the Mixer body: on a short pane the strips scroll their top rows out of view)
    let p = ui.painter_at(body);
    for (y, label) in legend_rows(&app.mix.multi.rows, body.min.y) {
        p.text(pos2(body.min.x + 6.0, y + 10.0), Align2::LEFT_CENTER, label, crate::look::regular(10.0), crate::look::text_dim());
    }
}

/// Delete in the Mixer. Strips with no track and no active input bus go at once; tracks, and
/// an aux whose input bus other strips feed, ask first.
pub fn delete_key(app: &mut App, strips: &[usize]) {
    let tracks = strips.iter().filter(|s| **s < AUX).count();
    let feeders = fed_by(app, strips);
    if tracks > 0 || !feeders.is_empty() {
        app.mix.multi.prompt = Some(Prompt { strips: strips.to_vec(), feeders: if tracks > 0 { Vec::new() } else { feeders } });
        return;
    }
    mixstate::delete_strips(app, strips);
}

/// Strips outside `strips` that send or output to the bus of an aux in `strips`.
pub fn fed_by(app: &App, strips: &[usize]) -> Vec<usize> {
    let buses: Vec<usize> = strips.iter().filter(|s| (AUX..VCA).contains(s)).filter_map(|s| app.auxes.get(s - AUX).map(|a| a.bus)).collect();
    let mut out = Vec::new();
    if buses.is_empty() {
        return out;
    }
    let mut all: Vec<usize> = (0..app.project.as_ref().map_or(0, |p| p.tracks.len())).collect();
    all.extend((0..app.auxes.len()).map(|k| AUX + k));
    for s in all.into_iter().filter(|s| !strips.contains(s)) {
        let sends = app.sends.get(&s).is_some_and(|v| v.iter().any(|x| buses.contains(&x.bus)));
        let outs = matches!(mixstate::output_of(app, s), crate::audio::Out::Bus(b) if buses.contains(&b));
        let multi = s < AUX && app.mix.multi.routing.added.get(&s).is_some_and(|v| v.iter().any(|b| buses.contains(b)));
        if sends || outs || multi {
            out.push(s);
        }
    }
    out
}

/// Carries out the answer to the question.
pub fn answer(app: &mut App, choice: Choice) {
    let Some(p) = app.mix.multi.prompt.take() else { return };
    if choice == Choice::Keep && p.feeders.is_empty() {
        // (the tracks stay, unassigned: only the aux and VCA strips of the selection go)
        let rest: Vec<usize> = p.strips.iter().copied().filter(|s| *s >= AUX).collect();
        mixstate::delete_strips(app, &rest);
        return;
    }
    let mut strips: Vec<usize> = p.strips.clone();
    let mut tracks: Vec<usize> = Vec::new();
    if p.feeders.is_empty() {
        let proj = app.project.as_ref();
        tracks = strips
            .iter()
            .copied()
            .filter(|s| *s < AUX)
            .filter(|t| choice == Choice::All || proj.and_then(|p| p.tracks.get(*t)).is_some_and(|t| t.regions.is_empty()))
            .collect();
    } else if choice == Choice::All {
        tracks = p.feeders.iter().copied().filter(|s| *s < AUX).collect();
        strips.extend(p.feeders.iter().copied().filter(|s| *s >= AUX));
    }
    let auxes: Vec<usize> = strips.into_iter().filter(|s| *s >= AUX).collect();
    mixstate::delete_strips(app, &auxes);
    if !tracks.is_empty() {
        crate::tracksel::delete_tracks(app, &tracks);
    }
}

/// The question's window.
pub fn prompt_ui(app: &mut App, ctx: &egui::Context) {
    let Some(p) = app.mix.multi.prompt.clone() else { return };
    let mut pick = None;
    egui::Window::new("Delete Channel Strips").id(egui::Id::unique("mixmulti-delete")).collapsible(false).resizable(false).anchor(Align2::CENTER_CENTER, vec2(0.0, 0.0)).show(ctx, |ui| {
        if p.feeders.is_empty() {
            ui.label("Some of the channel strips are assigned to tracks. Delete the tracks too?");
            ui.horizontal(|ui| {
                if ui.button("Delete Tracks with Content").clicked() {
                    pick = Some(Choice::All);
                }
                if ui.button("Delete Empty Tracks Only").clicked() {
                    pick = Some(Choice::EmptyOnly);
                }
                if ui.button("Keep Tracks Unassigned").clicked() {
                    pick = Some(Choice::Keep);
                }
            });
        } else {
            ui.label("The input bus of the aux is fed by other channel strips. Delete those strips too?");
            ui.horizontal(|ui| {
                if ui.button("Delete Them").clicked() {
                    pick = Some(Choice::All);
                }
                if ui.button("Delete Aux Only").clicked() {
                    pick = Some(Choice::EmptyOnly);
                }
                if ui.button("Cancel").clicked() {
                    app.mix.multi.prompt = None;
                }
            });
        }
    });
    if let Some(c) = pick {
        answer(app, c);
    }
}

/// Gain's versions on an output strip (it has no mono-to-stereo conversion): a stereo output
/// takes the stereo plug-in, a mono one the mono plug-in. Other strips: Mono, Mono -> Stereo,
/// Stereo by the strip's format.
pub fn gain_versions(mono_strip: bool, output: bool) -> Vec<(&'static str, bool)> {
    if output {
        vec![("Mono", mono_strip), ("Stereo", !mono_strip)]
    } else {
        vec![("Mono", mono_strip), ("Mono -> Stereo", mono_strip), ("Stereo", !mono_strip)]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app() -> App {
        let ctx = egui::Context::default();
        App::new(&eframe::CreationContext::_new_kittest(ctx), None)
    }

    fn multi_app() -> App {
        let mut a = app();
        a.set_project(crate::demo::song(), true);
        a.instrument_choice.insert(0, "Ultrabeat".into());
        picked(&mut a, 0, true);
        a
    }

    #[test]
    fn add_makes_auxes_for_next_pairs_and_delete_removes_the_last() {
        let mut a = multi_app();
        assert!(is_multi(&a, 0));
        let before = a.auxes.len();
        let k1 = add(&mut a, 0).unwrap();
        let k2 = add(&mut a, 0).unwrap();
        assert_eq!(a.auxes.len(), before + 2);
        assert_eq!(a.mix.multi.routing.added[&0], vec![a.auxes[k1].bus, a.auxes[k2].bus]);
        assert_eq!(engine_map(&a)[&0].len(), 2);
        let last_bus = a.auxes[k2].bus;
        assert!(remove_last(&mut a, 0));
        assert_eq!(a.auxes.len(), before + 1);
        assert!(!a.auxes.iter().any(|x| x.bus == last_bus));
        assert_eq!(a.mix.multi.routing.added[&0].len(), 1);
        // Mixer Undo brings the aux and its link back
        assert!(mixstate::undo(&mut a));
        assert_eq!(a.auxes.len(), before + 2);
        assert_eq!(a.mix.multi.routing.added[&0].len(), 2);
    }

    #[test]
    fn add_only_for_multi_output_instruments() {
        let mut a = app();
        a.set_project(crate::demo::song(), true);
        a.instrument_choice.insert(1, "Sampler".into());
        picked(&mut a, 1, true);
        assert!(!is_multi(&a, 1), "the Sampler doesn't render several outputs");
        assert!(add(&mut a, 1).is_none());
        // a Stereo pick turns it off again
        a.instrument_choice.insert(0, "Ultrabeat".into());
        picked(&mut a, 0, true);
        assert!(is_multi(&a, 0));
        picked(&mut a, 0, false);
        assert!(!is_multi(&a, 0) && engine_map(&a).is_empty());
    }

    #[test]
    fn deleted_tracks_move_the_entries_up() {
        let mut a = multi_app();
        a.mix.multi.routing.on.insert(2);
        a.mix.multi.routing.added.insert(2, vec![9]);
        tracks_removed(&mut a, &[0]);
        assert_eq!(a.mix.multi.routing.on.iter().copied().collect::<Vec<_>>(), vec![1]);
        assert_eq!(a.mix.multi.routing.added[&1], vec![9]);
    }

    #[test]
    fn other_tracks_and_legend_toggle() {
        let mut a = app();
        assert!(!other_tracks(&a) && legend_shown(&a));
        assert!(command(&mut a, "Show/Hide Other Tracks"));
        assert!(other_tracks(&a));
        assert!(command(&mut a, "Hide Legend"));
        assert!(!legend_shown(&a));
        assert_eq!(menu_label(&a, "Hide Legend").as_deref(), Some("Show Legend"));
        assert!(command(&mut a, "Show Legend"));
        assert!(legend_shown(&a) && menu_label(&a, "Hide Legend").is_none());
        assert!(!command(&mut a, "Nothing"));
    }

    #[test]
    fn unused_aux_goes_at_once_a_fed_one_asks() {
        let mut a = app();
        a.set_project(crate::demo::song(), true);
        let k = mixstate::new_aux(&mut a, Some(20));
        delete_key(&mut a, &[AUX + k]);
        assert!(a.mix.multi.prompt.is_none() && a.auxes.is_empty(), "no feeders: deleted at once");
        let k = mixstate::new_aux(&mut a, Some(20));
        mixstate::set_output(&mut a, 1, crate::audio::Out::Bus(20));
        assert_eq!(fed_by(&a, &[AUX + k]), vec![1]);
        delete_key(&mut a, &[AUX + k]);
        assert!(a.mix.multi.prompt.is_some() && a.auxes.len() == 1, "fed: asks first");
        answer(&mut a, Choice::EmptyOnly);
        assert!(a.auxes.is_empty());
    }

    #[test]
    fn deleting_track_strips_asks_which_tracks() {
        let mut a = app();
        a.set_project(crate::demo::song(), true);
        let n = a.project.as_ref().unwrap().tracks.len();
        delete_key(&mut a, &[0]);
        assert!(a.mix.multi.prompt.is_some());
        answer(&mut a, Choice::Keep);
        assert_eq!(a.project.as_ref().unwrap().tracks.len(), n, "kept");
        delete_key(&mut a, &[0]);
        answer(&mut a, Choice::All);
        assert_eq!(a.project.as_ref().unwrap().tracks.len(), n - 1);
    }

    #[test]
    fn output_strip_inserts_need_no_mono_to_stereo() {
        assert!(gain_versions(false, false).iter().any(|(v, _)| *v == "Mono -> Stereo"));
        let out = gain_versions(false, true);
        assert!(!out.iter().any(|(v, _)| *v == "Mono -> Stereo"));
        assert_eq!(out, vec![("Mono", false), ("Stereo", true)]);
        assert_eq!(gain_versions(true, true), vec![("Mono", true), ("Stereo", false)]);
    }
}
