//! Creating tracks by dragging audio onto the track headers (Logic Pro 13, "Create tracks using
//! drag and drop"): while audio files (Project Audio, All Files, the Browser's audio loops, or
//! files from the file manager) are dragged over the track header column, a "Create New Track
//! using" panel shows drop zones for the instrument the new track gets:
//! - one file: Quick Sampler (Original), Quick Sampler (Optimized), Sampler (Zone Per Note),
//!   Sample Alchemy, Drum Machine Designer;
//! - several files: Sampler (Chromatic Map), Sampler (Optimized Map), Drum Machine Designer.
//!
//! Quick Sampler takes Slice mode for rhythmic audio, One Shot for short sounds, else Classic;
//! Original keeps the file's tuning, loudness, loop and length, Optimized crops silence, tunes,
//! sets the gain and finds a loop. Sampler (Zone Per Note) cuts the file into a zone per note
//! (at its silences); Chromatic Map puts the files on successive keys, Optimized Map by their
//! analysed root keys. Drum Machine Designer slices one file onto pads (at its transients) with
//! a MIDI region triggering the slices as the file played, or puts several files a pad each;
//! several one-shots get a pattern region with a Step Sequencer row per pad. The new track's
//! plug-in window opens with Settings ▸ View ▸ Mixer ▸ Open plug-in window on insertion.
//!
//! Dropped on the header of a track playing Quick Sampler or Sample Alchemy, the file replaces
//! its sample; on a Sampler or Drum Machine Designer track it is added (a new zone / pad).
//! Audio dropped here is not bounced: it only becomes the instrument's sample.

use std::path::PathBuf;
use std::sync::Arc;

use egui::{pos2, vec2, Align2, Color32, Rect, Stroke};
use lg_core::TrackKind;

use crate::app::App;
use crate::browser::DragItem;
use crate::look;

pub const COMMANDS: &[&str] = &[];

thread_local! {
    static HEADERS: std::cell::Cell<Rect> = const { std::cell::Cell::new(Rect::NOTHING) };
}

/// The track header column (tracks.rs tells each frame).
pub fn note_headers(r: Rect) {
    HEADERS.with(|c| c.set(r));
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Zone {
    QuickOriginal,
    QuickOptimized,
    SamplerPerNote,
    SampleAlchemy,
    Dmd,
    SamplerChromatic,
    SamplerOptimized,
}

impl Zone {
    pub fn label(self) -> &'static str {
        match self {
            Zone::QuickOriginal => "Quick Sampler (Original)",
            Zone::QuickOptimized => "Quick Sampler (Optimized)",
            Zone::SamplerPerNote => "Sampler (Zone Per Note)",
            Zone::SampleAlchemy => "Sample Alchemy",
            Zone::Dmd => "Drum Machine Designer",
            Zone::SamplerChromatic => "Sampler (Chromatic Map)",
            Zone::SamplerOptimized => "Sampler (Optimized Map)",
        }
    }

    fn instrument(self) -> &'static str {
        match self {
            Zone::QuickOriginal | Zone::QuickOptimized => "Quick Sampler",
            Zone::SampleAlchemy => "Sample Alchemy",
            Zone::Dmd => "Drum Machine Designer",
            _ => "Sampler",
        }
    }
}

/// The zones offered: single-file zones (Quick Sampler, Sampler Zone Per Note, Sample Alchemy)
/// only for one file.
pub fn zones_for(n: usize) -> Vec<Zone> {
    match n {
        0 => Vec::new(),
        1 => vec![Zone::QuickOriginal, Zone::QuickOptimized, Zone::SamplerPerNote, Zone::SampleAlchemy, Zone::Dmd],
        _ => vec![Zone::SamplerChromatic, Zone::SamplerOptimized, Zone::Dmd],
    }
}

/// The audio files a drag carries.
pub fn files_of(items: &[DragItem]) -> Vec<PathBuf> {
    items
        .iter()
        .filter_map(|d| match d {
            DragItem::File(p, _) => Some(p.clone()),
            DragItem::Item(i) => i.path.clone(),
        })
        .filter(|p| crate::soundlib::is_audio(p))
        .collect()
}

/// Where the zones go in the header column: under the last track when there is room, else
/// over the column from its top.
fn zone_rects(app: &App, headers: Rect, n: usize) -> (Rect, Vec<Rect>) {
    let h = 40.0;
    let total = 28.0 + n as f32 * (h + 6.0);
    let rows = crate::trackarea::rows(app);
    let end = rows.last().map_or(0.0, |r| r.y + r.h) - app.scroll_y + headers.min.y;
    let top = if end + total + 8.0 <= headers.max.y { end + 8.0 } else { headers.min.y + 8.0 };
    let panel = Rect::from_min_size(pos2(headers.min.x + 6.0, top), vec2(headers.width() - 12.0, total));
    let rects = (0..n).map(|k| Rect::from_min_size(pos2(panel.min.x + 6.0, panel.min.y + 24.0 + k as f32 * (h + 6.0)), vec2(panel.width() - 12.0, h))).collect();
    (panel, rects)
}

/// The track whose header is under `at` and whose instrument takes dropped samples.
fn sample_track(app: &App, headers: Rect, at: egui::Pos2) -> Option<usize> {
    let rows = crate::trackarea::rows(app);
    let t = crate::trackarea::row_at(&rows, at.y - headers.min.y + app.scroll_y)?.t;
    let inst = app.instrument_choice.get(&t)?;
    matches!(inst.as_str(), "Quick Sampler" | "Sample Alchemy" | "Sampler" | "Drum Machine Designer").then_some(t)
}

/// Each frame of a drag: the zones over the header column, and the drop on one. True when the
/// pointer is over the header column with audio (the drag is this file's).
pub fn frame(app: &mut App, ctx: &egui::Context, items: &[DragItem], pos: Option<egui::Pos2>, released: bool) -> bool {
    let headers = HEADERS.with(|c| c.get());
    let Some(at) = pos else { return false };
    if !headers.is_positive() || !headers.contains(at) {
        return false;
    }
    let files = files_of(items);
    if files.is_empty() || ctx.input(|i| i.modifiers.command) {
        return false;
    }
    let zones = zones_for(files.len());
    let (panel, rects) = zone_rects(app, headers, zones.len());
    let hit = rects.iter().position(|r| r.contains(at));
    let onto = if hit.is_none() && !panel.contains(at) { sample_track(app, headers, at) } else { None };
    let p = ctx.layer_painter(egui::LayerId::new(egui::Order::Foreground, egui::Id::new("lg-dropzones")));
    p.rect_filled(panel, 8.0, Color32::from_rgba_unmultiplied(28, 28, 30, 235));
    p.rect_stroke(panel, 8.0, Stroke::new(1.0, look::line()), egui::StrokeKind::Inside);
    p.text(pos2(panel.min.x + 10.0, panel.min.y + 12.0), Align2::LEFT_CENTER, "Create New Track using", look::semibold(11.0), look::text_dim());
    for (k, (z, r)) in zones.iter().zip(&rects).enumerate() {
        let on = hit == Some(k);
        p.rect_filled(*r, 6.0, if on { look::accent() } else { look::group_bg() });
        p.rect_stroke(*r, 6.0, Stroke::new(1.0, if on { Color32::WHITE } else { look::line() }), egui::StrokeKind::Inside);
        p.text(r.center(), Align2::CENTER_CENTER, z.label(), look::regular(12.0), if on { Color32::WHITE } else { look::text() });
    }
    if let Some(t) = onto {
        let rows = crate::trackarea::rows(app);
        if let Some(row) = rows.iter().find(|r| r.t == t) {
            let y = headers.min.y + row.y - app.scroll_y;
            p.rect_stroke(Rect::from_min_size(pos2(headers.min.x + 1.0, y + 1.0), vec2(headers.width() - 2.0, row.h - 2.0)), 4.0, Stroke::new(2.0, look::accent()), egui::StrokeKind::Inside);
        }
    }
    if released {
        if let Some(k) = hit {
            create(app, zones[k], &files);
        } else if let Some(t) = onto {
            onto_track(app, t, &files);
        }
    }
    true
}

/// A Quick Sampler mode for a file: Slice for rhythmic audio (a tempo is found), One Shot for
/// a short sound (under a second), else Classic.
pub fn quick_mode(a: &lg_synth::wav::Audio) -> usize {
    let secs = a.frames() as f32 / a.rate.max(1) as f32;
    if secs >= 1.0 && lg_synth::quick::detect_tempo(a).is_some() {
        2
    } else if secs < 1.0 {
        1
    } else {
        0
    }
}

fn stem(f: &std::path::Path) -> String {
    f.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default()
}

fn sample_data(a: &lg_synth::wav::Audio) -> lg_synth::sampler::SampleData {
    lg_synth::sampler::SampleData { rate: a.rate as f32, ch: a.channels.iter().take(2).cloned().map(lg_synth::sampler::Pcm::F32).collect() }
}

/// A zone dropped on: the new instrument track with the files loaded.
pub fn create(app: &mut App, zone: Zone, files: &[PathBuf]) {
    let Some(first) = files.first() else { return };
    app.checkpoint("New Track");
    let name = if files.len() == 1 { stem(first) } else { zone.instrument().to_string() };
    let Some(t) = crate::browser::new_track(app, &name, TrackKind::Instrument) else { return };
    crate::trackarea::sync(app);
    app.instrument_choice.insert(t, zone.instrument().into());
    app.load_engine();
    let Some(id) = crate::instwin::track_id(app, t) else { return };
    match zone {
        Zone::QuickOriginal | Zone::QuickOptimized => {
            crate::quickwin::load(app, t, first, zone == Zone::QuickOptimized);
            if let Ok(a) = lg_synth::wav::read_audio(first) {
                crate::instwin::set_params(app, t, &[(lg_synth::quick::MODE, quick_mode(&a) as f32)]);
            }
        }
        Zone::SampleAlchemy => crate::salchwin::load(app, t, first),
        Zone::SamplerPerNote | Zone::SamplerChromatic | Zone::SamplerOptimized => {
            let how = match zone {
                Zone::SamplerPerNote => lg_synth::sampler_doc::Drop::SplitAtSilence,
                Zone::SamplerOptimized => lg_synth::sampler_doc::Drop::Optimized,
                _ => lg_synth::sampler_doc::Drop::Chromatic,
            };
            let mut d = lg_synth::sampler_doc::SamplerDoc::new();
            d.name = name.clone();
            d.add_files(files, how);
            app.inst.docs.insert(id, d);
        }
        Zone::Dmd => dmd(app, t, id, files),
    }
    crate::instwin::bump(app, t);
    app.load_engine();
    app.selected_track = Some(t);
    if app.logic_settings.on(crate::prefs::OPEN_ON_INSERT) {
        app.plugin_window = Some(t);
    }
    app.after_edit();
}

/// The slices of one file for the pads: (start, end) frames at its transients.
pub fn slices_of(a: &lg_synth::wav::Audio) -> Vec<(usize, usize)> {
    let n = a.frames();
    let mut cuts = lg_synth::quick::detect_slices(&sample_data(a), 0, n, 0.5);
    cuts.retain(|&c| c > 0 && c < n);
    cuts.insert(0, 0);
    cuts.dedup();
    cuts.truncate(16);
    cuts.iter().enumerate().map(|(k, &s)| (s, cuts.get(k + 1).copied().unwrap_or(n))).filter(|(s, e)| e > s).collect()
}

/// Drum Machine Designer: one file sliced onto pads from C1 (36) with a MIDI region playing the
/// slices where they were; several files a pad each, and for one-shots a pattern region with a
/// row per pad.
fn dmd(app: &mut App, t: usize, id: u64, files: &[PathBuf]) {
    let mut pads = crate::dmdwin::Pads::default();
    let bpm = app.tempo();
    let ticks = |frames: usize, rate: u32| ((frames as f64 / rate.max(1) as f64) * bpm / 60.0 * lg_core::events::PPQ as f64) as u32;
    let mut notes = Vec::new();
    let mut length = 0;
    if let [f] = files {
        let Ok(a) = lg_synth::wav::read_audio(f) else { return };
        for (k, (s, e)) in slices_of(&a).into_iter().enumerate() {
            let key = 36 + k as u8;
            let piece = lg_synth::wav::Audio { rate: a.rate, channels: a.channels.iter().map(|c| c[s.min(c.len())..e.min(c.len())].to_vec()).collect(), loop_points: None, root: None };
            pads.pads.insert(key, crate::dmdwin::PadDoc { name: format!("{} {}", stem(f), k + 1), file: None, audio: Some(Arc::new(piece)), quick: Vec::new() });
            notes.push(lg_core::events::Note { channel: 0, pitch: key, velocity: 100, pos: ticks(s, a.rate), len: ticks(e - s, a.rate).max(1), muted: false });
        }
        length = ticks(a.frames(), a.rate);
    } else {
        for (k, f) in files.iter().take(16).enumerate() {
            let Ok(a) = lg_synth::wav::read_audio(f) else { continue };
            let key = 36 + k as u8;
            pads.pads.insert(key, crate::dmdwin::PadDoc { name: stem(f), file: Some(f.clone()), audio: Some(Arc::new(a)), quick: Vec::new() });
        }
    }
    let n_pads = pads.pads.len();
    app.inst.pads.insert(id, pads);
    if !notes.is_empty() {
        let bar = app.bar_ticks();
        let len = length.div_ceil(bar).max(1) * bar;
        if let Some(tr) = app.project.as_mut().and_then(|p| p.tracks.get_mut(t)) {
            tr.regions.push(lg_core::Region { name: tr.name.clone(), start: 0, length: len, notes, audio: None, muted: false, source: None, origin: None, props: Default::default(), ext: Default::default() });
        }
    } else if n_pads > 1 {
        // one-shots: a pattern region with a Step Sequencer row per pad
        if let Some(tr) = app.project.as_mut().and_then(|p| p.tracks.get_mut(t)) {
            tr.extra.set.default_region = lg_core::trackmix::RegionType::Pattern;
        }
        app.selected_track = Some(t);
        app.selected_region = None;
        let ctx = app.ctx.clone();
        app.key_command(&ctx, "Create Pattern Region");
    }
}

/// A file dropped on a Quick Sampler or Sample Alchemy track's header replaces its sample; on a
/// Sampler or Drum Machine Designer track it is added (a zone on the next key / the next pad).
pub fn onto_track(app: &mut App, t: usize, files: &[PathBuf]) {
    let Some(inst) = app.instrument_choice.get(&t).cloned() else { return };
    let Some(id) = crate::instwin::track_id(app, t) else { return };
    match inst.as_str() {
        "Quick Sampler" => crate::quickwin::load(app, t, &files[0], false),
        "Sample Alchemy" => crate::salchwin::load(app, t, &files[0]),
        "Sampler" => {
            crate::instwin::checkpoint(app, t, "Add Samples");
            let mut d = app.inst.docs.remove(&id).unwrap_or_else(lg_synth::sampler_doc::SamplerDoc::new);
            let next = d.zones.iter().map(|z| z.key_hi).max().map_or(48, |k| k.saturating_add(1).min(127));
            for (k, f) in files.iter().enumerate() {
                d.add_files(std::slice::from_ref(f), lg_synth::sampler_doc::Drop::Key(next.saturating_add(k as u8).min(127)));
            }
            app.inst.docs.insert(id, d);
        }
        "Drum Machine Designer" => {
            crate::instwin::checkpoint(app, t, "Add Pads");
            let mut pads = app.inst.pads.remove(&id).unwrap_or_default();
            for f in files {
                let Ok(a) = lg_synth::wav::read_audio(f) else { continue };
                let Some(key) = (36u8..=127).find(|k| !pads.pads.contains_key(k)) else { break };
                pads.pads.insert(key, crate::dmdwin::PadDoc { name: stem(f), file: Some(f.clone()), audio: Some(Arc::new(a)), quick: Vec::new() });
            }
            app.inst.pads.insert(id, pads);
        }
        _ => return,
    }
    crate::instwin::bump(app, t);
    app.load_engine();
    app.selected_track = Some(t);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn single_file_zones_only_for_one_file() {
        assert_eq!(zones_for(1).len(), 5);
        let multi = zones_for(3);
        assert_eq!(multi, vec![Zone::SamplerChromatic, Zone::SamplerOptimized, Zone::Dmd]);
        assert!(!multi.iter().any(|z| matches!(z, Zone::QuickOriginal | Zone::QuickOptimized | Zone::SampleAlchemy | Zone::SamplerPerNote)));
        assert_eq!(Zone::SampleAlchemy.instrument(), "Sample Alchemy");
    }

    #[test]
    fn quick_sampler_mode_and_slices() {
        let rate = 48_000u32;
        let short = lg_synth::wav::Audio { rate, channels: vec![vec![0.5; rate as usize / 4]], loop_points: None, root: None };
        assert_eq!(quick_mode(&short), 1, "a short sound: One Shot");
        // four clicks a beat apart at 120 bpm
        let mut c = vec![0.0f32; rate as usize * 2];
        for k in 0..4 {
            for i in 0..2000 {
                c[k * rate as usize / 2 + i] = if i % 40 < 20 { 0.9 } else { -0.9 };
            }
        }
        let a = lg_synth::wav::Audio { rate, channels: vec![c], loop_points: None, root: None };
        let s = slices_of(&a);
        assert!(s.len() >= 2 && s[0].0 == 0, "{s:?}");
        assert!(s.windows(2).all(|w| w[0].1 == w[1].0));
    }

    #[test]
    fn dropping_on_a_zone_makes_the_track() {
        let ctx = egui::Context::default();
        let mut a = App::new(&eframe::CreationContext::_new_kittest(ctx), None);
        a.set_project(crate::demo::song(), true);
        let dir = std::env::temp_dir().join(format!("lg-dz-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let f = dir.join("hit.wav");
        crate::projaudio::write_wav(&f, &[vec![0.5f32; 4800]], 48_000, 48_000, 16).unwrap();
        let n = a.project.as_ref().unwrap().tracks.len();
        create(&mut a, Zone::Dmd, &[f.clone(), f.clone()]);
        let t = n;
        assert_eq!(a.project.as_ref().unwrap().tracks.len(), n + 1);
        assert_eq!(a.instrument_choice.get(&t).map(String::as_str), Some("Drum Machine Designer"));
        let id = crate::instwin::track_id(&a, t).unwrap();
        assert_eq!(a.inst.pads.get(&id).map(|p| p.pads.len()), Some(2));
        onto_track(&mut a, t, &[f.clone()]);
        assert_eq!(a.inst.pads.get(&id).map(|p| p.pads.len()), Some(3), "a drop on the header adds a pad");
        create(&mut a, Zone::SamplerChromatic, &[f.clone(), f.clone()]);
        let id2 = crate::instwin::track_id(&a, n + 1).unwrap();
        assert_eq!(a.inst.docs.get(&id2).map(|d| d.zones.len()), Some(2));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
