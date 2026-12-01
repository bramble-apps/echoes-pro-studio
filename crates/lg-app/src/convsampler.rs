//! Convert Regions to New Sampler Track (⌃E; the audio region shortcut menu's Convert ▸ Convert
//! to New Sampler Track…), as Logic 13's sheet: Create Zones From (Regions / Transient Markers),
//! Instrument (Drum Machine Designer / Alchemy / Sampler), Create '1Shot' Zones, Instrument
//! Name, Trigger Note Range (two pop-up menus; or play the low and then the high key while the
//! sheet is open), Map evenly across trigger note range, the summary line, Cancel and OK. OK makes
//! a new track whose Sampler has a zone per region (in timeline order, on successive keys from
//! the range's lowest note) or, for one region and transient markers, a zone per slice from its
//! first transient (Drum Machine Designer: a pad each); and a MIDI region of trigger notes at the
//! regions' (or transients') positions, so it plays as before.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;

use egui::vec2;

use crate::app::App;
use crate::instwin;

pub const COMMANDS: &[&str] = &["Convert Regions to New Sampler Track…", "Convert to New Sampler Track…"];

/// One zone to make: a stretch of a file, where its trigger note goes.
#[derive(Clone, Debug, PartialEq)]
pub struct Piece {
    pub file: PathBuf,
    /// Frames in the file.
    pub start: usize,
    pub end: usize,
    /// The trigger note's position and length (project ticks).
    pub at: u32,
    pub len: u32,
}

#[derive(Clone)]
struct Dlg {
    regions: Vec<(usize, usize)>,
    transients: bool,
    /// 0 Drum Machine Designer, 1 Alchemy, 2 Sampler.
    instrument: u8,
    one_shot: bool,
    name: String,
    lo: u8,
    hi: u8,
    even: bool,
    /// Keys played while the sheet is open: the next one sets the low (false) or high (true) key.
    learn_high: bool,
    /// How many zones the choice makes (the summary line).
    zones: usize,
}

fn dlg_id() -> egui::Id {
    egui::Id::unique("convert-sampler-dialog")
}

/// The keys the pieces go on: successive keys from the range's lowest note, as many as fit.
pub fn assign_keys(n: usize, lo: u8, hi: u8) -> Vec<u8> {
    let (lo, hi) = (lo.min(hi), lo.max(hi));
    (0..n).map(|k| lo as usize + k).take_while(|&k| k <= hi as usize).map(|k| k as u8).collect()
}

/// Map evenly across the trigger note range: each piece gets an equal share of the keys
/// (low key, high key); its trigger note is the share's lowest key.
pub fn even_ranges(n: usize, lo: u8, hi: u8) -> Vec<(u8, u8)> {
    let (lo, hi) = (lo.min(hi) as usize, lo.max(hi) as usize);
    let keys = hi - lo + 1;
    let n = n.min(keys);
    (0..n).map(|k| ((lo + k * keys / n) as u8, (lo + (k + 1) * keys / n - 1) as u8)).collect()
}

/// Slices of a region from its first transient: each runs to the next transient (the last to the
/// region's end). `trs` are (frame in the file, tick) pairs inside the region.
pub fn slices(file: &std::path::Path, end_frame: usize, end_tick: u32, trs: &[(usize, u32)]) -> Vec<Piece> {
    let mut v: Vec<(usize, u32)> = trs.to_vec();
    v.sort();
    v.dedup_by_key(|x| x.0);
    (0..v.len())
        .map(|i| {
            let (s, at) = v[i];
            let (e, to) = v.get(i + 1).copied().unwrap_or((end_frame, end_tick));
            Piece { file: file.to_path_buf(), start: s, end: e.max(s + 1), at, len: to.saturating_sub(at).max(1) }
        })
        .collect()
}

/// The audio regions the command works on: the selected ones, else the selected region.
fn targets(app: &App) -> Vec<(usize, usize)> {
    let Some(p) = &app.project else { return Vec::new() };
    let is_audio = |&(t, r): &(usize, usize)| p.tracks.get(t).and_then(|tr| tr.regions.get(r)).is_some_and(|g| g.audio.is_some());
    let mut v: Vec<(usize, usize)> = app.selected_regions.iter().copied().filter(is_audio).collect();
    if v.is_empty() {
        v.extend(app.selected_region.filter(is_audio));
    }
    // timeline order
    v.sort_by_key(|&(t, r)| (p.tracks[t].regions[r].start, t));
    v.dedup();
    v
}

pub fn command(app: &mut App, ctx: &egui::Context, name: &str) -> bool {
    if !COMMANDS.contains(&name) {
        return false;
    }
    let regions = targets(app);
    let Some(&(t, r)) = regions.first() else {
        app.tell("Select one or more audio regions to convert");
        return true;
    };
    let name = app.project.as_ref().map(|p| p.tracks[t].regions[r].name.clone()).unwrap_or_default();
    ctx.data_mut(|d| d.insert_temp(dlg_id(), Some(Dlg { regions, transients: false, instrument: 2, one_shot: false, name, lo: 0, hi: 127, even: false, learn_high: false, zones: 0 })));
    app.inst.last_played = None;
    true
}

/// A region's file, its offset and length in the file (frames) and its ticks.
fn span(app: &App, t: usize, r: usize) -> Option<(PathBuf, usize, usize, u32, u32, u32)> {
    let g = app.project.as_ref()?.tracks.get(t)?.regions.get(r)?;
    let a = g.audio.as_ref()?;
    let rate = crate::projaudio::file_info(&a.file).map(|i| i.rate).unwrap_or(crate::audio::rate());
    let off = app.audio_edit.regions.get(&(t, r)).map_or(0, |x| x.offset);
    let secs = app.seconds_at((g.start + g.length) as f64) - app.seconds_at(g.start as f64);
    let len = (secs.min(a.seconds.max(0.0)).max(0.0) * rate as f64).round() as usize;
    Some((a.file.clone(), off, len.max(1), g.start, g.length, rate))
}

/// The pieces for the dialog's choice.
fn pieces(app: &mut App, d: &Dlg) -> Vec<Piece> {
    if d.transients && d.regions.len() == 1 {
        let (t, r) = d.regions[0];
        if let Some((file, off, len, start, length, rate)) = span(app, t, r) {
            let s0 = app.seconds_at(start as f64);
            let trs: Vec<(usize, u32)> = crate::flex::transient_ticks(app, t, r)
                .into_iter()
                .filter(|&k| k >= start && k < start + length)
                .map(|k| (off + ((app.seconds_at(k as f64) - s0).max(0.0) * rate as f64).round() as usize, k))
                .collect();
            if !trs.is_empty() {
                return slices(&file, off + len, start + length, &trs);
            }
        }
    }
    d.regions.iter().filter_map(|&(t, r)| span(app, t, r)).map(|(file, off, len, start, length, _)| Piece { file, start: off, end: off + len, at: start, len: length.max(1) }).collect()
}

/// OK: the new track, its Sampler and the trigger region.
fn convert(app: &mut App, d: &Dlg) {
    let list = pieces(app, d);
    let ranges: Vec<(u8, u8)> = if d.even { even_ranges(list.len(), d.lo, d.hi) } else { assign_keys(list.len(), d.lo, d.hi).into_iter().map(|k| (k, k)).collect() };
    let keys: Vec<u8> = ranges.iter().map(|r| r.0).collect();
    if keys.is_empty() {
        app.tell("Nothing to convert");
        return;
    }
    if d.instrument == 0 {
        return convert_dmd(app, d, &list, &keys);
    }
    if d.instrument == 1 {
        return convert_alchemy(app, d, &list, &ranges);
    }
    let mut cache: HashMap<PathBuf, Arc<lg_synth::sampler::SampleData>> = HashMap::new();
    let mut doc = lg_synth::sampler_doc::SamplerDoc::new();
    doc.name = d.name.clone();
    for (p, &(key, top)) in list.iter().zip(&ranges) {
        let data = match cache.get(&p.file) {
            Some(x) => x.clone(),
            None => {
                let Ok(a) = lg_synth::wav::read_audio(&p.file) else { continue };
                let x = Arc::new(lg_synth::sampler::SampleData { rate: a.rate as f32, ch: a.channels.into_iter().take(2).map(lg_synth::sampler::Pcm::F32).collect() });
                cache.insert(p.file.clone(), x.clone());
                x
            }
        };
        let zs = doc.add_loaded(vec![(p.file.clone(), data, None, Some(key))], lg_synth::sampler_doc::Drop::Key(key));
        if let Some(&zi) = zs.first() {
            let z = &mut doc.zones[zi];
            z.key_lo = key;
            z.key_hi = top;
            z.root = key;
            z.pitch = false;
            z.one_shot = d.one_shot;
            z.start = p.start;
            z.end = p.end;
        }
    }
    let Some((nt, nid)) = new_track(app, d, &list, &keys) else { return };
    app.instrument_choice.insert(nt, "Sampler".into());
    app.inst.docs.insert(nid, doc);
    finish(app, nt);
}

/// The new track with the trigger region (one undo step): (index, id).
fn new_track(app: &mut App, d: &Dlg, list: &[Piece], keys: &[u8]) -> Option<(usize, u64)> {
    app.checkpoint("Convert Regions to New Sampler Track");
    // (Logic: the new track goes below the source regions' track, the source regions are
    // muted (dimmed) and the new region is selected)
    let sel = app.region_selection();
    let below = sel.iter().map(|x| x.0).max().map(|t| t + 1);
    let p = app.project.as_mut()?;
    for &(t, r) in &sel {
        if let Some(g) = p.tracks.get_mut(t).and_then(|tr| tr.regions.get_mut(r)) {
            g.muted = true;
        }
    }
    let mut tr = lg_core::Track::new(&d.name, lg_core::TrackKind::Instrument);
    tr.row = p.tracks.len() as u32 + 1;
    let at = list.iter().map(|x| x.at).min().unwrap_or(0);
    let end = list.iter().map(|x| x.at + x.len).max().unwrap_or(at + 1);
    let notes = list.iter().zip(keys).map(|(x, &k)| lg_core::events::Note { channel: 0, pitch: k, velocity: 100, pos: x.at, len: x.len, muted: false }).collect();
    tr.regions.push(lg_core::Region { name: d.name.clone(), start: at, length: end.saturating_sub(at).max(1), notes, audio: None, muted: false, source: None, origin: None, props: Default::default(), ext: Default::default() });
    let nt = below.unwrap_or(p.tracks.len()).min(p.tracks.len()).min(app.programs.len());
    p.tracks.insert(nt, tr);
    app.programs.insert(nt, crate::app::program_for(&d.name, lg_core::TrackKind::Instrument));
    crate::trackarea::sync(app);
    app.select_regions(vec![(nt, 0)]);
    Some((nt, instwin::track_id(app, nt)?))
}

fn finish(app: &mut App, nt: usize) {
    app.load_engine();
    instwin::bump(app, nt);
    app.selected_track = Some(nt);
    app.after_edit();
}

/// Instrument: Alchemy — source A in sampler mode, a zone per piece (its stretch of the file)
/// on its key range.
fn convert_alchemy(app: &mut App, d: &Dlg, list: &[Piece], ranges: &[(u8, u8)]) {
    use lg_synth::alchemy_zones as az;
    let mut cache: HashMap<PathBuf, Arc<az::ZAudio>> = HashMap::new();
    let mut g = az::Group::new("Group 1");
    for (p, &(key, top)) in list.iter().zip(ranges) {
        let a = match cache.get(&p.file) {
            Some(a) => a.clone(),
            None => {
                let Ok(a) = lg_synth::wav::read_audio(&p.file) else { continue };
                let x = Arc::new(az::ZAudio { ch: a.channels, rate: a.rate as f32 });
                cache.insert(p.file.clone(), x.clone());
                x
            }
        };
        g.zones.push(alchemy_zone(p, a, key, top));
    }
    let keys: Vec<u8> = ranges.iter().map(|r| r.0).collect();
    let Some((nt, _)) = new_track(app, d, list, &keys) else { return };
    let mut doc = az::ZoneDoc::default();
    doc.src[0].groups.push(g);
    app.instrument_choice.insert(nt, "Alchemy".into());
    finish(app, nt);
    crate::instwin::set_params(app, nt, &[(277, 1.0), (az::SAMP_ON, 1.0), (313, 0.0)]);
    crate::alchemywin::store_zones(app, nt, doc);
    instwin::bump(app, nt);
}

/// One converted piece as an Alchemy zone: the key range, the file stretch, no pitch tracking
/// beyond its root.
pub fn alchemy_zone(p: &Piece, a: Arc<lg_synth::alchemy_zones::ZAudio>, key: u8, top: u8) -> lg_synth::alchemy_zones::Zone {
    let name = p.file.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let mut z = lg_synth::alchemy_zones::Zone::new(&name, Some(p.file.clone()), Some(a), key);
    z.lo_key = key;
    z.hi_key = top.max(key);
    z.start = p.start as u32;
    z.end = p.end as u32;
    z.loop_start = z.start;
    z.loop_end = z.end;
    z
}

/// Instrument: Drum Machine Designer — a pad per piece (its stretch of the file), on the keys.
fn convert_dmd(app: &mut App, d: &Dlg, list: &[Piece], keys: &[u8]) {
    // (as Logic's: every zone on its own subtrack (a Quick Sampler with the piece) and pad of the
    // Drum Machine Designer stack)
    let mut cache: HashMap<PathBuf, Arc<lg_synth::wav::Audio>> = HashMap::new();
    let mut subs: Vec<(u8, String, Vec<f32>)> = Vec::new();
    for (k, (p, &key)) in list.iter().zip(keys).enumerate() {
        let a = match cache.get(&p.file) {
            Some(a) => a.clone(),
            None => {
                let Ok(a) = lg_synth::wav::read_audio(&p.file) else { continue };
                let a = Arc::new(a);
                cache.insert(p.file.clone(), a.clone());
                a
            }
        };
        subs.push((key, format!("{} {}", d.name, k + 1), interleaved_piece(&a.channels, p.start, p.end)));
    }
    let Some((nt, _)) = new_track(app, d, list, keys) else { return };
    app.instrument_choice.insert(nt, "Drum Machine Designer".into());
    crate::dmdstack::make_main(app, nt);
    for (key, name, mix) in subs {
        if let Some((path, _)) = crate::freeze::write_bounce_typed(app, &name, &mix) {
            crate::dmdstack::sample_sub(app, nt, key, &name, &path);
        }
    }
    finish(app, nt);
}

/// A piece of a file (frames start..end) as interleaved stereo (mono doubled).
pub fn interleaved_piece(ch: &[Vec<f32>], start: usize, end: usize) -> Vec<f32> {
    let l = ch.first().map(|c| &c[start.min(c.len())..end.min(c.len())]).unwrap_or(&[]);
    let r = ch.get(1).map(|c| &c[start.min(c.len())..end.min(c.len())]).unwrap_or(l);
    l.iter().zip(r).flat_map(|(a, b)| [*a, *b]).collect()
}

fn note_menu(ui: &mut egui::Ui, id: &str, v: &mut u8) {
    let shown = |n: u8| format!("{}  ({n})", crate::app::note_name(n));
    egui::ComboBox::from_id_salt(id).selected_text(shown(*v)).width(124.0).height(300.0).show_ui(ui, |ui| {
        for n in 0..=127u8 {
            ui.selectable_value(v, n, shown(n));
        }
    });
}

/// A form row: the label right-aligned in the left column, the control at its right.
fn row(ui: &mut egui::Ui, label: &str, body: impl FnOnce(&mut egui::Ui)) {
    ui.horizontal(|ui| {
        ui.allocate_ui_with_layout(vec2(LABEL_W, 20.0), egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.label(egui::RichText::new(label).size(13.0));
        });
        body(ui);
    });
}

const LABEL_W: f32 = 236.0;

/// The sheet (drawn every frame while open).
pub fn dialog(app: &mut App, ctx: &egui::Context) {
    let Some(mut d) = ctx.data(|x| x.get_temp::<Option<Dlg>>(dlg_id())).flatten() else { return };
    // keys played while the sheet is open set the Trigger Note Range: low, then high
    if let Some(n) = app.inst.last_played.take() {
        if d.learn_high {
            d.lo = d.lo.min(n);
            d.hi = n.max(d.lo);
        } else {
            d.lo = n;
        }
        d.learn_high = !d.learn_high;
    }
    if d.zones == 0 {
        d.zones = pieces(app, &d).len();
    }
    let mut done: Option<bool> = None;
    let single = d.regions.len() == 1;
    let before = (d.transients, d.lo, d.hi, d.even);
    let frame = egui::Frame::new().fill(crate::look::window_bg()).stroke(egui::Stroke::new(1.0, egui::Color32::from_gray(0x50))).corner_radius(10.0).inner_margin(egui::Margin::symmetric(16, 14));
    egui::Window::new("Convert Regions to New Sampler Track").title_bar(false).frame(frame).collapsible(false).resizable(false).anchor(egui::Align2::CENTER_CENTER, vec2(0.0, 0.0)).show(ctx, |ui| {
        ui.set_width(510.0);
        ui.spacing_mut().item_spacing.y = 6.0;
        ui.vertical_centered(|ui| ui.label(egui::RichText::new("Convert Regions to New Sampler Track").font(crate::look::bold(13.0))));
        ui.add_space(4.0);
        row(ui, "Create Zones From:", |ui| {
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 1.0;
                ui.radio_value(&mut d.transients, false, "Regions");
                ui.add_enabled_ui(single, |ui| ui.radio_value(&mut d.transients, true, "Transient Markers"));
            });
        });
        row(ui, "Instrument:", |ui| {
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 1.0;
                ui.radio_value(&mut d.instrument, 0, "Drum Machine Designer");
                ui.radio_value(&mut d.instrument, 1, "Alchemist");
                ui.radio_value(&mut d.instrument, 2, "Sampler");
            });
        });
        row(ui, "Create '1Shot' Zones:", |ui| {
            ui.checkbox(&mut d.one_shot, "");
        });
        row(ui, "Instrument Name:", |ui| {
            ui.add(egui::TextEdit::singleline(&mut d.name).desired_width(ui.available_width()));
        });
        row(ui, "Trigger Note Range:", |ui| {
            note_menu(ui, "conv-lo", &mut d.lo);
            note_menu(ui, "conv-hi", &mut d.hi);
        });
        row(ui, "Map evenly across trigger note range:", |ui| {
            ui.checkbox(&mut d.even, "");
        });
        ui.add_space(6.0);
        let keys = (d.hi as usize).saturating_sub(d.lo as usize) + 1;
        ui.label(egui::RichText::new(format!("OK creates an instrument with {} zones (of a maximum of {keys}) from {} selected region(s), including a MIDI trigger region.", d.zones.min(keys), d.regions.len())).size(11.5));
        ui.add_space(10.0);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let ok = egui::Button::new(egui::RichText::new("OK").size(13.0).color(egui::Color32::WHITE)).fill(crate::look::accent()).min_size(vec2(66.0, 24.0));
            if ui.add(ok).clicked() || ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                done = Some(true);
            }
            if ui.add(egui::Button::new(egui::RichText::new("Cancel").size(13.0)).min_size(vec2(66.0, 24.0))).clicked() || ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                done = Some(false);
            }
        });
    });
    if before != (d.transients, d.lo, d.hi, d.even) {
        d.zones = 0;
    }
    match done {
        Some(ok) => {
            ctx.data_mut(|x| x.insert_temp::<Option<Dlg>>(dlg_id(), None));
            if ok {
                if d.name.trim().is_empty() {
                    d.name = "Sampler".into();
                }
                convert(app, &d);
            }
        }
        None => {
            ctx.data_mut(|x| x.insert_temp(dlg_id(), Some(d)));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_alchemy_zone_plays_its_piece_on_its_keys() {
        let a = Arc::new(lg_synth::alchemy_zones::ZAudio { ch: vec![vec![0.0; 1000]], rate: 48000.0 });
        let p = Piece { file: PathBuf::from("/x/Drums.wav"), start: 100, end: 400, at: 0, len: 960 };
        let z = alchemy_zone(&p, a, 36, 36);
        assert_eq!((z.lo_key, z.hi_key, z.key, z.start, z.end), (36, 36, 36, 100, 400));
        assert_eq!(z.name, "Drums");
    }

    #[test]
    fn a_dmd_piece_is_its_stretch_in_stereo() {
        let v = interleaved_piece(&[vec![0.0, 1.0, 2.0, 3.0]], 1, 3);
        assert_eq!(v, vec![1.0, 1.0, 2.0, 2.0]);
    }

    #[test]
    fn keys_go_up_from_the_lowest_note_and_stop_at_the_top() {
        assert_eq!(assign_keys(3, 36, 96), vec![36, 37, 38]);
        assert_eq!(assign_keys(5, 60, 62), vec![60, 61, 62]);
        assert_eq!(assign_keys(2, 62, 60), vec![60, 61]);
    }

    #[test]
    fn even_mapping_shares_the_range() {
        assert_eq!(even_ranges(2, 0, 127), vec![(0, 63), (64, 127)]);
        assert_eq!(even_ranges(3, 60, 62), vec![(60, 60), (61, 61), (62, 62)]);
        assert_eq!(even_ranges(5, 60, 61).len(), 2);
    }

    #[test]
    fn slices_run_from_the_first_transient_to_the_next() {
        let f = std::path::Path::new("/x.wav");
        let s = slices(f, 1000, 4000, &[(600, 2400), (100, 400), (300, 1200)]);
        assert_eq!(s.len(), 3);
        assert_eq!((s[0].start, s[0].end, s[0].at, s[0].len), (100, 300, 400, 800));
        assert_eq!((s[2].start, s[2].end, s[2].at, s[2].len), (600, 1000, 2400, 1600));
    }
}
