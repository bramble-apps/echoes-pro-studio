//! Insert a plug-in on a track by drag and drop, as Logic's: audio files (or loops and one-shots
//! from the Browser) dragged over the header of a software instrument track with no instrument
//! show the Insert Plug-in dialog's zones: Quick Sampler (the mode chosen by the material:
//! Slice, One Shot or Classic), Alchemy (Sample Alchemy's additive, granular and spectral
//! analysis) and Drum Machine Designer (one file: sliced onto the pads with a MIDI region that
//! triggers the slices; several: each on its own pad). Quick Sampler and Alchemy take one file
//! only. Over a Drum Machine Designer track the dialog is Add Sample to: the files go on its
//! lowest-numbered unassigned pads. Over a track that already has Quick Sampler or Alchemy the
//! dialog is Replace existing sound with: Quick Sampler (Original) or (Optimized: tuning found,
//! loops found, silence cropped), or Alchemy's import modes (Additive, Spectral, Granular,
//! Sampler); over a Sampler track it is Add new zones (Chromatic Map, Optimized Map). The plug-in
//! window opens after.

use std::path::PathBuf;
use std::sync::Arc;

use egui::{pos2, vec2, Align2, Color32, Rect, Stroke};

use crate::app::App;
use crate::browser::DragItem;
use crate::look;
use crate::soundlib as sl;

const ZONES: [&str; 3] = ["Quick Sampler", "Alchemy", "Drum Machine Designer"];

/// The dialog a header offers.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Mode {
    /// No instrument yet: Insert Plug-in.
    Insert,
    /// A Drum Machine Designer: Add Sample to.
    Dmd,
    /// Quick Sampler / Alchemy: Replace existing sound with.
    Replace(&'static str),
    /// Sampler: Add new zones.
    AddZones,
}

/// A dialog's title and zones.
fn dialog(mode: Mode) -> (&'static str, Vec<&'static str>) {
    match mode {
        Mode::Insert => ("Insert Plug-in", ZONES.to_vec()),
        Mode::Dmd => ("Add Sample to", vec!["Drum Machine Designer"]),
        Mode::Replace("Quick Sampler") => ("Replace existing sound with", vec!["Quick Sampler (Original)", "Quick Sampler (Optimized)"]),
        Mode::Replace(_) => ("Replace existing sound with", vec!["Additive", "Spectral", "Granular", "Sampler"]),
        Mode::AddZones => ("Add new zones", vec!["Chromatic Map", "Optimized Map"]),
    }
}

/// What a track with instrument `plugin` offers (None: no drop).
fn mode_for(plugin: &str, empty: bool) -> Option<Mode> {
    match plugin {
        "Drum Machine Designer" => Some(Mode::Dmd),
        "Quick Sampler" => Some(Mode::Replace("Quick Sampler")),
        "Alchemy" => Some(Mode::Replace("Alchemy")),
        "Sampler" => Some(Mode::AddZones),
        _ => empty.then_some(Mode::Insert),
    }
}

/// What the header under the pointer offers: (track, the dialog).
fn target(app: &App, at: egui::Pos2) -> Option<(usize, Mode)> {
    let lanes = app.br.lanes;
    if !(at.x < lanes.min.x && at.x >= lanes.min.x - app.header_w && at.y >= lanes.min.y && at.y < lanes.max.y) {
        return None;
    }
    let rows = crate::trackarea::rows(app);
    let t = crate::trackarea::row_at(&rows, at.y - lanes.min.y + app.scroll_y)?.t;
    let tr = app.project.as_ref()?.tracks.get(t)?;
    if tr.kind != lg_core::TrackKind::Instrument {
        return None;
    }
    let choice = app.instrument_choice.get(&t).cloned().unwrap_or_default();
    let hosted = tr.plugins.iter().any(|u| u.slot == 2);
    mode_for(sl::plugin_of(&choice), choice.is_empty() && !hosted).map(|m| (t, m))
}

fn files_of(items: &[DragItem]) -> Vec<PathBuf> {
    items.iter().filter_map(|i| match i {
        DragItem::Item(it) => it.path.clone(),
        DragItem::File(f, _) => Some(f.clone()),
    }).filter(|p| sl::is_audio(p)).collect()
}

/// The zones' rects for a dialog anchored at `a`.
fn zone_rects(a: egui::Pos2, n: usize) -> Vec<Rect> {
    (0..n).map(|k| Rect::from_min_size(a + vec2(10.0, 30.0 + k as f32 * 46.0), vec2(200.0, 40.0))).collect()
}

/// Each frame while a Browser drag is on: the dialog over an instrument track's header, and the
/// drop on one of its zones. True when the drag is over a header (the caller then skips its own
/// drop).
pub fn hover(app: &mut App, ctx: &egui::Context, items: &[DragItem], pos: Option<egui::Pos2>, released: bool) -> bool {
    let Some(at) = pos else { return false };
    let anchor_id = egui::Id::new("hdrdrop-anchor");
    let mut anchor: Option<(usize, egui::Pos2)> = ctx.data(|d| d.get_temp(anchor_id));
    let files = files_of(items);
    // still over the dialog of the header hovered last: it stays put
    let over_dialog = anchor.is_some_and(|(_, a)| Rect::from_min_size(a, vec2(220.0, 40.0 + 46.0 * 4.0)).contains(at));
    let tgt = if over_dialog { anchor.and_then(|(t, _)| target_track(app, t)) } else { target(app, at) };
    let Some((t, mode)) = tgt.filter(|_| !files.is_empty()) else {
        ctx.data_mut(|d| d.remove::<(usize, egui::Pos2)>(anchor_id));
        return false;
    };
    if anchor.is_none_or(|(at_t, _)| at_t != t) {
        anchor = Some((t, pos2(app.br.lanes.min.x - app.header_w + 20.0, at.y - 20.0)));
        ctx.data_mut(|d| d.insert_temp(anchor_id, anchor.unwrap_or((t, at))));
    }
    let Some((_, a)) = anchor else { return false };
    let dmd = mode == Mode::Dmd;
    let (title, zones) = dialog(mode);
    let rects = zone_rects(a, zones.len());
    let single = files.len() == 1;
    let hit = rects.iter().position(|r| r.contains(at));
    let p = ctx.layer_painter(egui::LayerId::new(egui::Order::Foreground, egui::Id::new("hdrdrop")));
    let panel = Rect::from_min_size(a, vec2(220.0, 36.0 + 46.0 * zones.len() as f32));
    p.rect_filled(panel, 10.0, look::pane_bg());
    p.rect_stroke(panel, 10.0, Stroke::new(1.0, look::line()), egui::StrokeKind::Inside);
    p.text(a + vec2(12.0, 10.0), Align2::LEFT_TOP, title, look::semibold(12.0), look::text());
    for (k, (r, z)) in rects.iter().zip(&zones).enumerate() {
        let ok = single || *z == "Drum Machine Designer" || mode == Mode::AddZones || *z == "Sampler";
        let on = hit == Some(k) && ok;
        p.rect_filled(*r, 8.0, if on { look::accent() } else { look::group_bg() });
        let sub = match *z {
            "Quick Sampler" => "Slice, One Shot or Classic",
            "Alchemy" => "Additive, Granular or Spectral",
            "Quick Sampler (Original)" => "The material as it is",
            "Quick Sampler (Optimized)" => "Tuning, loop and silence crop",
            "Additive" | "Spectral" | "Granular" => "Resynthesis of the file",
            "Sampler" => "Zones mapped by pitch",
            "Chromatic Map" => "Zone per file, chromatically",
            "Optimized Map" => "Zone per note, by pitch",
            _ if dmd => "Lowest unassigned pads",
            _ if single => "Slices onto pads",
            _ => "Each file on its own pad",
        };
        let col = if !ok { look::text_dim() } else if on { Color32::WHITE } else { look::text() };
        p.text(r.left_center() + vec2(10.0, -7.0), Align2::LEFT_CENTER, *z, look::semibold(12.0), col);
        p.text(r.left_center() + vec2(10.0, 8.0), Align2::LEFT_CENTER, if ok { sub } else { "One file only" }, look::regular(10.0), col);
    }
    if released {
        ctx.data_mut(|d| d.remove::<(usize, egui::Pos2)>(anchor_id));
        if let Some(k) = hit {
            let z = zones[k];
            match mode {
                Mode::Replace(_) | Mode::AddZones => {
                    if single || mode == Mode::AddZones || z == "Sampler" {
                        replace_on(app, t, z, &files);
                    }
                }
                _ if single || z == "Drum Machine Designer" => drop_on(app, t, z, dmd, &files),
                _ => {}
            }
        }
    }
    true
}

fn target_track(app: &App, t: usize) -> Option<(usize, Mode)> {
    let choice = app.instrument_choice.get(&t).cloned().unwrap_or_default();
    Some((t, mode_for(sl::plugin_of(&choice), true)?))
}

/// The files dropped on a Replace existing sound with / Add new zones zone of track `t`.
fn replace_on(app: &mut App, t: usize, zone: &str, files: &[PathBuf]) {
    match zone {
        "Quick Sampler (Original)" | "Quick Sampler (Optimized)" => {
            crate::quickwin::load(app, t, &files[0], zone.ends_with("(Optimized)"));
        }
        "Chromatic Map" | "Optimized Map" => {
            let Some(id) = crate::instwin::track_id(app, t) else { return };
            if !app.inst.docs.contains_key(&id) {
                let doc = crate::instwin::with_inst(app, t, |s: &mut lg_synth::sampler::Sampler| lg_synth::sampler_doc::SamplerDoc::from_zones(s.zones(), &s.name)).unwrap_or_else(lg_synth::sampler_doc::SamplerDoc::new);
                app.inst.docs.insert(id, doc);
            }
            crate::instwin::checkpoint(app, t, "Add Zones");
            let how = if zone == "Optimized Map" { lg_synth::sampler_doc::Drop::Optimized } else { lg_synth::sampler_doc::Drop::Chromatic };
            if let Some(d) = app.inst.docs.get_mut(&id) {
                d.add_files(files, how);
            }
            crate::instwin::bump(app, t);
        }
        _ => {
            use crate::alchimport as ai;
            let mode = match zone {
                "Additive" => ai::M_ADD,
                "Spectral" => ai::M_SPEC,
                "Granular" => ai::M_GRAN,
                _ => ai::M_SAMP,
            };
            let groups = if mode == ai::M_SAMP { vec![files.to_vec()] } else { vec![vec![files[0].clone()]] };
            let req = ai::Request { src: 0, purpose: ai::Purpose::Source, groups, mode, ..Default::default() };
            let mut doc = crate::instwin::track_id(app, t).and_then(|id| app.inst.alch_zones.get(&id).cloned()).unwrap_or_default();
            ai::run(app, t, req, &mut doc);
        }
    }
    app.selected_track = Some(t);
    app.plugin_window = Some(t);
}

/// The files dropped on a zone of track `t`'s dialog.
pub fn drop_on(app: &mut App, t: usize, zone: &str, dmd_track: bool, files: &[PathBuf]) {
    if dmd_track {
        crate::dmdwin::add_samples(app, t, files);
        app.plugin_window = Some(t);
        return;
    }
    app.checkpoint("Insert Plug-in");
    match zone {
        "Quick Sampler" => {
            app.instrument_choice.insert(t, sl::sampler_choice("Quick Sampler", &[(60, files[0].clone())]));
        }
        "Alchemy" => {
            app.instrument_choice.insert(t, sl::sampler_choice("Sample Alchemy", &[(60, files[0].clone())]));
        }
        _ if files.len() == 1 => {
            // one file: sliced at its transients onto the pads, with a region of the slices
            slice_to_pads(app, t, &files[0]);
        }
        _ => {
            let list: Vec<(u8, PathBuf)> = files.iter().take(48).enumerate().map(|(k, f)| (36 + k as u8, f.clone())).collect();
            app.instrument_choice.insert(t, sl::sampler_choice("Drum Machine Designer", &list));
        }
    }
    app.selected_track = Some(t);
    app.after_edit();
    app.plugin_window = Some(t);
}

/// The slices of a file (its transients) on DMD pads from C1, and a MIDI region at the
/// playhead's bar that plays them in order.
fn slice_to_pads(app: &mut App, t: usize, f: &std::path::Path) {
    let Ok(a) = lg_synth::wav::read_audio(f) else { return };
    let n = a.frames();
    let data = lg_synth::sampler::SampleData { rate: a.rate as f32, ch: a.channels.iter().map(|c| lg_synth::sampler::Pcm::F32(c.clone())).collect() };
    let mut cuts = lg_synth::quick::detect_slices(&data, 0, n, 0.5);
    if cuts.first() != Some(&0) {
        cuts.insert(0, 0);
    }
    cuts.truncate(48);
    app.instrument_choice.insert(t, "Drum Machine Designer".into());
    app.load_engine();
    let Some(id) = crate::instwin::track_id(app, t) else { return };
    let mut pads = crate::dmdwin::Pads::default();
    for (k, &x) in cuts.iter().enumerate() {
        let y = cuts.get(k + 1).copied().unwrap_or(n);
        let piece = lg_synth::wav::Audio { rate: a.rate, channels: a.channels.iter().map(|c| c[x.min(c.len())..y.min(c.len())].to_vec()).collect(), loop_points: None, root: None };
        pads.pads.insert(36 + k as u8, crate::dmdwin::PadDoc { name: format!("Slice {}", k + 1), file: None, audio: Some(Arc::new(piece)), quick: Vec::new() });
    }
    app.inst.pads.insert(id, pads);
    let bpm = app.tempo().max(1.0);
    let ticks = |frames: usize| (frames as f64 / a.rate.max(1) as f64 * bpm / 60.0 * lg_core::events::PPQ as f64).round() as u32;
    let bar = app.bar_ticks().max(1);
    let at = (app.position().max(0.0) as u32 / bar) * bar;
    let notes = cuts.iter().enumerate().map(|(k, &x)| {
        let y = cuts.get(k + 1).copied().unwrap_or(n);
        lg_core::events::Note { channel: 0, pitch: 36 + k as u8, velocity: 100, pos: at + ticks(x), len: ticks(y - x).max(10), muted: false }
    }).collect();
    if let Some(tr) = app.project.as_mut().and_then(|p| p.tracks.get_mut(t)) {
        tr.regions.push(lg_core::Region { name: "Slice Pattern".into(), start: at, length: ticks(n).max(1), notes, audio: None, muted: false, source: None, origin: None, props: Default::default(), ext: Default::default() });
        tr.regions.sort_by_key(|r| r.start);
    }
    crate::instwin::bump(app, t);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dialogs_follow_the_track_instrument() {
        assert_eq!(mode_for("", true), Some(Mode::Insert));
        assert_eq!(mode_for("", false), None);
        assert_eq!(dialog(mode_for("Quick Sampler", false).unwrap()), ("Replace existing sound with", vec!["Quick Sampler (Original)", "Quick Sampler (Optimized)"]));
        assert_eq!(dialog(mode_for("Alchemy", false).unwrap()).0, "Replace existing sound with");
        assert_eq!(dialog(mode_for("Sampler", false).unwrap()), ("Add new zones", vec!["Chromatic Map", "Optimized Map"]));
        assert_eq!(dialog(mode_for("Drum Machine Designer", false).unwrap()).0, "Add Sample to");
    }

    #[test]
    fn zones_stack_under_the_title() {
        let r = zone_rects(pos2(0.0, 0.0), 3);
        assert_eq!(r.len(), 3);
        assert!(r[0].max.y < r[1].min.y && r[1].max.y < r[2].min.y);
    }
}
