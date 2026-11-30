//! AAF export and import, as Logic's:
//! - File ▸ Export ▸ Project as AAF File… (and the key command Export Project as AAF File): a
//!   "Save AAF File As" dialog with the Sample Rate (44.1 / 48 / 88.2 / 96 kHz), Bit Depth (16 /
//!   24 bit), File Type (WAVE / AIFF) and Dither Type (None, or the Bounce window's POWr #1–#3
//!   and UV22HR) of the audio files. Each audio region is written as a file of its own
//!   (as it plays: gain, fades) and software instrument tracks are bounced to audio first, as
//!   the Final Cut Pro XML export does (external MIDI tracks are left out); the AAF holds the
//!   regions as clips at their positions (an instrument track's point into its bounce) and the track's volume automation; the audio goes in "<name> Audio" beside
//!   the .aaf, referenced by file:// locators.
//! - File ▸ Import ▸ AAF…, File ▸ Open of an .aaf, and the All Files Browser: the clips of the
//!   AAF's composition on new audio tracks at their positions with their source offsets, and
//!   the volume automation (one undo step).
//!
//! The file format itself is lg_core::aaf.

use std::path::{Path, PathBuf};

use crate::app::App;
use crate::share::{Dither, FileType};

pub const COMMANDS: &[&str] = &["Export Project as AAF File", "Export Project as AAF File…", "Project as AAF File…", "AAF…"];

/// The dialog's lists: sample rates (Hz), bit depths, file types, dither types.
pub const RATES: [u32; 4] = [44_100, 48_000, 88_200, 96_000];
pub const BITS: [u16; 2] = [16, 24];
pub const FILE_TYPES: [FileType; 2] = [FileType::Wave, FileType::Aiff];
pub const DITHERS: [Dither; 5] = Dither::ALL;

#[derive(Clone, Debug, Default)]
pub struct State {
    pub dialog: Option<Dialog>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Dialog {
    pub name: String,
    pub rate: u32,
    pub bits: u16,
    pub file_type: FileType,
    pub dither: Dither,
}

impl Dialog {
    pub fn new(name: String) -> Dialog {
        Dialog { name, rate: 48_000, bits: 24, file_type: FileType::Wave, dither: Dither::None }
    }
}

/// "44.1 kHz" for a rate in Hz.
pub fn rate_name(r: u32) -> String {
    let k = r as f64 / 1000.0;
    if r % 1000 == 0 { format!("{} kHz", r / 1000) } else { format!("{k} kHz") }
}

pub fn is_aaf(p: &Path) -> bool {
    p.extension().is_some_and(|e| e.eq_ignore_ascii_case("aaf"))
}

pub fn command(app: &mut App, name: &str) -> bool {
    match name {
        "Export Project as AAF File" | "Export Project as AAF File…" | "Project as AAF File…" => {
            if let Some(p) = app.project.as_ref() {
                app.aaf.dialog = Some(Dialog::new(p.name.clone()));
            }
            true
        }
        "AAF…" => {
            let path = if app.automated { std::env::var_os("LG_AAF_IN").map(PathBuf::from) } else { kn_ui::files::FileDialog::new().set_title("Import AAF").add_filter("AAF", &["aaf"]).pick_file() };
            if let Some(p) = path {
                import(app, &p);
            }
            true
        }
        _ => false,
    }
}

fn db(g: f32) -> f32 {
    if g <= 0.0 { -96.0 } else { 20.0 * g.log10() }
}

/// Imports an AAF's audio clips on new audio tracks (one undo step), with their volume
/// automation.
pub fn import(app: &mut App, path: &Path) {
    let model = match lg_core::aaf::read(path) {
        Ok(m) => m,
        Err(e) => {
            app.tell(format!("Couldn't read the AAF file: {e}"));
            return;
        }
    };
    if model.tracks.is_empty() {
        app.tell("No audio clips in this AAF file");
        return;
    }
    if app.project.is_none() {
        return;
    }
    app.checkpoint("Import AAF");
    let er = model.edit_rate.max(1) as f64;
    let rate = crate::audio::rate() as f64;
    let mut missing = 0;
    for tr in &model.tracks {
        let mut t = lg_core::Track::new(&tr.name, lg_core::TrackKind::Audio);
        for c in &tr.clips {
            if !c.file.exists() {
                missing += 1;
            }
            let (start, length, offset) = (c.start as f64 / er, c.length as f64 / er, c.offset as f64 / er);
            let from = crate::smarttempo::tick_at(app, start).max(0.0) as u32;
            let to = crate::smarttempo::tick_at(app, start + length).max(0.0) as u32;
            let seconds = crate::soundlib::audio_seconds(&c.file).unwrap_or(offset + length);
            let mut props: lg_core::project::RegionProps = Default::default();
            props.audio_offset = (offset * rate) as u32;
            t.regions.push(lg_core::Region { name: c.file.file_stem().map(|n| n.to_string_lossy().to_string()).unwrap_or_default(), start: from, length: to.saturating_sub(from).max(1), notes: Vec::new(), audio: Some(lg_core::project::AudioRef { file: c.file.clone(), seconds }), muted: false, source: None, origin: None, props, ext: Default::default() });
        }
        let pts: Vec<(u32, u8)> = tr.volume.iter().map(|v| (crate::smarttempo::tick_at(app, v.sample as f64 / er).max(0.0) as u32, crate::automation::db_to_logic(db(v.gain)).round().clamp(0.0, 127.0) as u8)).collect();
        if pts.len() > 1 {
            t.automation.push(lg_core::project::AutoLane { param: 7, points: pts, ..Default::default() });
        } else if let Some(v) = pts.first() {
            t.volume_db = crate::automation::logic_to_db(v.1 as f32);
        }
        // pan: automation (0 … 127, 64 centre) when it moves, else the track's pan
        let pans: Vec<(u32, u8)> = tr.pan.iter().map(|v| (crate::smarttempo::tick_at(app, v.sample as f64 / er).max(0.0) as u32, pan_to_logic(v.gain))).collect();
        if pans.len() > 1 {
            t.automation.push(lg_core::project::AutoLane { param: 10, points: pans, ..Default::default() });
        } else if let Some(v) = tr.pan.first() {
            t.pan = v.gain.clamp(-1.0, 1.0);
        }
        if let Some(p) = app.project.as_mut() {
            p.tracks.push(t);
        }
        app.programs.push(0);
    }
    crate::trackarea::sync(app);
    app.dirty = true;
    app.load_engine();
    let n = model.tracks.len();
    let mut msg = format!("Imported {n} track{} from the AAF file", if n == 1 { "" } else { "s" });
    if missing > 0 {
        msg += &format!("; {missing} audio file(s) weren't found");
    }
    if model.skipped > 0 {
        msg += &format!("; {} clip(s) with embedded audio weren't imported", model.skipped);
    }
    app.tell(msg);
}

/// The export dialog.
pub fn window(app: &mut App, ctx: &egui::Context) {
    let Some(mut d) = app.aaf.dialog.clone() else { return };
    let mut close = false;
    let mut go = false;
    egui::Window::new("Save AAF File As").collapsible(false).resizable(false).anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0)).show(ctx, |ui| {
        egui::Grid::new("aaf-options").num_columns(2).spacing([12.0, 6.0]).show(ui, |ui| {
            ui.label("Save As:");
            ui.add(egui::TextEdit::singleline(&mut d.name).desired_width(240.0));
            ui.end_row();
            ui.label("Sample Rate:");
            egui::ComboBox::from_id_salt("aaf-rate").selected_text(rate_name(d.rate)).show_ui(ui, |ui| {
                for r in RATES {
                    ui.selectable_value(&mut d.rate, r, rate_name(r));
                }
            });
            ui.end_row();
            ui.label("Bit Depth:");
            egui::ComboBox::from_id_salt("aaf-bits").selected_text(format!("{}-bit", d.bits)).show_ui(ui, |ui| {
                for b in BITS {
                    ui.selectable_value(&mut d.bits, b, format!("{b}-bit"));
                }
            });
            ui.end_row();
            ui.label("File Type:");
            egui::ComboBox::from_id_salt("aaf-type").selected_text(d.file_type.name()).show_ui(ui, |ui| {
                for t in FILE_TYPES {
                    ui.selectable_value(&mut d.file_type, t, t.name());
                }
            });
            ui.end_row();
            ui.label("Dither Type:");
            egui::ComboBox::from_id_salt("aaf-dither").selected_text(d.dither.name()).show_ui(ui, |ui| {
                for t in DITHERS {
                    ui.selectable_value(&mut d.dither, t, t.name());
                }
            });
            ui.end_row();
        });
        ui.label(egui::RichText::new("Audio regions are written as audio files, and software instrument tracks bounced, into a folder beside the AAF file; external MIDI tracks are left out.").color(crate::look::text_dim()).font(crate::look::regular(11.0)));
        ui.horizontal(|ui| {
            if ui.button("Cancel").clicked() {
                close = true;
            }
            if ui.button("Save").clicked() {
                go = true;
            }
        });
    });
    app.aaf.dialog = if close || go { None } else { Some(d.clone()) };
    if go {
        let dir = if app.automated { std::env::var_os("LG_AAF_DIR").map(PathBuf::from) } else { kn_ui::files::FileDialog::new().set_title("Save AAF File To").pick_folder() };
        if let Some(dir) = dir {
            export(app, &dir, &d);
        }
    }
}

/// The regions of a track as clips into its bounce (merged where they touch or overlap), in
/// samples at `rate`; `frames` is the bounce's length.
fn region_clips(app: &App, t: usize, file: &Path, frames: u64, rate: u32, channels: u16) -> Vec<lg_core::aaf::Clip> {
    let at = |tick: u32| (app.seconds_at(tick as f64) * rate as f64).round().max(0.0) as u64;
    let mut spans: Vec<(u64, u64)> = app.project.as_ref().and_then(|p| p.tracks.get(t)).map(|tr| tr.regions.iter().filter(|r| !r.muted).map(|r| (at(r.start), at(r.start + r.length).min(frames))).filter(|(a, b)| b > a).collect()).unwrap_or_default();
    if spans.is_empty() {
        spans.push((0, frames));
    }
    spans.sort();
    let mut merged: Vec<(u64, u64)> = Vec::new();
    for (a, b) in spans {
        match merged.last_mut() {
            Some(l) if a <= l.1 => l.1 = l.1.max(b),
            _ => merged.push((a, b)),
        }
    }
    merged.into_iter().filter(|(a, b)| b > a).map(|(a, b)| lg_core::aaf::Clip { file: file.to_path_buf(), start: a, offset: a, length: b - a, channels }).collect()
}

/// Pan -1 … 1 as Logic's automation value (0 … 127, 64 centre), and back.
pub fn pan_to_logic(p: f32) -> u8 {
    (64.0 + p.clamp(-1.0, 1.0) * 63.0).round().clamp(0.0, 127.0) as u8
}

pub fn logic_to_pan(v: f32) -> f32 {
    ((v - 64.0) / 63.0).clamp(-1.0, 1.0)
}

/// A track's pan automation as AAF points (-1 … 1); its pan knob when it has none.
fn pan_of(app: &App, tr: &lg_core::Track, rate: u32) -> Vec<lg_core::aaf::VolPoint> {
    let pts = tr.automation.iter().find(|a| a.param == 10 && a.plugin.is_none() && !a.muted).map(|a| a.points.clone()).unwrap_or_default();
    if pts.is_empty() {
        vec![lg_core::aaf::VolPoint { sample: 0, gain: tr.pan }]
    } else {
        pts.iter().map(|(tk, v)| lg_core::aaf::VolPoint { sample: (app.seconds_at(*tk as f64) * rate as f64).round().max(0.0) as u64, gain: logic_to_pan(*v as f32) }).collect()
    }
}

/// A track's volume automation as AAF points (its fader level when it has none).
fn volume_of(app: &App, tr: &lg_core::Track, rate: u32) -> Vec<lg_core::aaf::VolPoint> {
    let pts = tr.automation.iter().find(|a| a.param == 7 && a.plugin.is_none() && !a.muted).map(|a| a.points.clone()).unwrap_or_default();
    if pts.is_empty() {
        vec![lg_core::aaf::VolPoint { sample: 0, gain: 10f32.powf(tr.volume_db / 20.0) }]
    } else {
        pts.iter().map(|(tk, v)| lg_core::aaf::VolPoint { sample: (app.seconds_at(*tk as f64) * rate as f64).round().max(0.0) as u64, gain: 10f32.powf(crate::automation::logic_to_db(*v as f32) / 20.0) }).collect()
    }
}

/// A file name for region `r` of track `tname` (no path separators).
pub fn region_file_name(tname: &str, rname: &str, k: usize, ext: &str) -> String {
    let clean = |x: &str| x.replace(['/', '\\', ':'], "-");
    format!("{} - {} #{:02}.{ext}", clean(tname), clean(rname), k + 1)
}

/// An audio track's regions, each written as its own file (the dialog's rate, depth, type and
/// dither) and placed as a clip; None for other tracks (they're bounced).
fn region_files(app: &mut App, t: usize, audio_dir: &Path, d: &Dialog) -> Option<Vec<lg_core::aaf::Clip>> {
    let tr = app.project.as_ref()?.tracks.get(t)?.clone();
    if tr.kind != lg_core::TrackKind::Audio || !tr.regions.iter().any(|r| r.audio.is_some()) {
        return None;
    }
    let mut clips = Vec::new();
    for (r, g) in tr.regions.iter().enumerate().filter(|(_, g)| g.audio.is_some() && !g.muted) {
        let t0 = app.seconds_at(g.start as f64);
        let Some(data) = crate::joinaudio::rendered(app, t, r, t0) else { continue };
        let chans: Vec<Vec<f32>> = (0..2)
            .map(|c| {
                let x: Vec<f32> = data.iter().skip(c).step_by(2).copied().collect();
                let mut x = crate::share::convert_rate(&x, crate::audio::rate(), d.rate);
                if d.bits < 32 {
                    crate::share::dither(&mut x, d.bits, d.dither, c as u64 + 1);
                }
                x
            })
            .collect();
        let frames = chans[0].len() as u64;
        let out = audio_dir.join(region_file_name(&tr.name, &g.name, r, d.file_type.ext()));
        if frames == 0 || crate::share::write_pcm(&out, &chans, d.rate, d.file_type, d.bits, None).is_err() {
            continue;
        }
        clips.push(lg_core::aaf::Clip { file: out, start: (t0 * d.rate as f64).round().max(0.0) as u64, offset: 0, length: frames, channels: 2 });
    }
    Some(clips)
}

/// Bounces the tracks into "<name> Audio" beside the AAF at the dialog's rate, depth, type and
/// dither, and writes it.
pub fn export(app: &mut App, dir: &Path, d: &Dialog) {
    let n = app.project.as_ref().map_or(0, |p| p.tracks.len());
    let audio_dir = dir.join(format!("{} Audio", d.name));
    let tmp = audio_dir.join(".bounce");
    if std::fs::create_dir_all(&tmp).is_err() {
        app.tell("Couldn't create the audio folder");
        return;
    }
    // (the bounce at the project's rate and 24 bit; converted below)
    let o = crate::freeze::ExportOpts { range: crate::freeze::Range::default(), tail: true, bits: 24, aiff: false, tempo_info: false, ..Default::default() };
    let mut tracks = Vec::new();
    for t in 0..n {
        // an audio track: each region's own audio (as it plays: gain, fades) in a file of its own
        if let Some(clips) = region_files(app, t, &audio_dir, d) {
            let Some(tr) = app.project.as_ref().and_then(|p| p.tracks.get(t)).cloned() else { continue };
            tracks.push(lg_core::aaf::Track { name: tr.name.clone(), clips, volume: volume_of(app, &tr, d.rate), pan: pan_of(app, &tr, d.rate) });
            continue;
        }
        let files = crate::freeze::export_tracks(app, &[t], &o, &tmp);
        let Some(f) = files.into_iter().next() else { continue };
        let Some(tr) = app.project.as_ref().and_then(|p| p.tracks.get(t)).cloned() else { continue };
        let Ok(src) = lg_audio::AudioFile::read(&f) else { continue };
        let ch = src.channels.max(1);
        let chans: Vec<Vec<f32>> = (0..ch)
            .map(|c| {
                let x: Vec<f32> = src.data.iter().skip(c).step_by(ch).copied().collect();
                let mut x = crate::share::convert_rate(&x, src.rate, d.rate);
                if d.bits < 32 {
                    crate::share::dither(&mut x, d.bits, d.dither, c as u64 + 1);
                }
                x
            })
            .collect();
        let frames = chans.first().map_or(0, |c| c.len()) as u64;
        let stem = f.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| tr.name.clone());
        let out = audio_dir.join(format!("{stem}.{}", d.file_type.ext()));
        if crate::share::write_pcm(&out, &chans, d.rate, d.file_type, d.bits, None).is_err() {
            continue;
        }
        let _ = std::fs::remove_file(&f);
        let volume = volume_of(app, &tr, d.rate);
        let clips = region_clips(app, t, &out, frames, d.rate, ch as u16);
        tracks.push(lg_core::aaf::Track { name: tr.name.clone(), clips, volume, pan: pan_of(app, &tr, d.rate) });
    }
    let _ = std::fs::remove_dir_all(&tmp);
    let model = lg_core::aaf::Model { name: d.name.clone(), edit_rate: d.rate, tracks, skipped: 0 };
    let path = dir.join(format!("{}.aaf", d.name));
    match lg_core::aaf::write(&model, d.rate, &path) {
        Ok(()) => app.tell(format!("Exported {} with {} tracks", path.file_name().unwrap_or_default().to_string_lossy(), model.tracks.len())),
        Err(e) => app.tell(format!("Couldn't write the AAF file: {e}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pan_values_map_to_logics() {
        assert_eq!((pan_to_logic(0.0), pan_to_logic(-1.0), pan_to_logic(1.0)), (64, 1, 127));
        assert!((logic_to_pan(127.0) - 1.0).abs() < 1e-6 && logic_to_pan(64.0) == 0.0);
    }

    #[test]
    fn region_files_are_named_by_track_and_region() {
        assert_eq!(region_file_name("Gtr/1", "Take: A", 0, "wav"), "Gtr-1 - Take- A #01.wav");
    }

    #[test]
    fn the_dialogs_lists_are_logics() {
        assert_eq!(RATES.map(rate_name), ["44.1 kHz", "48 kHz", "88.2 kHz", "96 kHz"]);
        assert_eq!(BITS, [16, 24]);
        assert_eq!(FILE_TYPES.map(|t| t.name()), ["WAVE", "AIFF"]);
        assert_eq!(DITHERS.map(|d| d.name()), ["None", "POWr #1 (Dithering)", "POWr #2 (Noise Shaping)", "POWr #3 (Noise Shaping)", "UV22HR"]);
        let d = Dialog::new("Song".into());
        assert_eq!((d.rate, d.bits, d.file_type, d.dither), (48_000, 24, FileType::Wave, Dither::None));
    }

    #[test]
    fn the_commands_are_registered_and_aaf_files_recognised() {
        for c in ["Export Project as AAF File", "Project as AAF File…", "AAF…"] {
            assert!(COMMANDS.contains(&c));
        }
        assert!(is_aaf(Path::new("/x/Mix.AAF")) && is_aaf(Path::new("a.aaf")) && !is_aaf(Path::new("a.xml")));
    }
}
