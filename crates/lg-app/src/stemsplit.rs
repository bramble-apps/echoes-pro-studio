//! Stem Splitter (the audio region's Processing ▸ Stem Splitter…, key commands for its eight
//! presets): the window with Logic's presets and a checkbox per stem (Vocals, Drums, Bass,
//! Guitar, Piano, Other; Individual Kit Pieces: Kick, Snare, Tom, Hi-Hat, Cymbal, Other) and the
//! submix of the unchecked stems; Apply renders the selected audio region, separates it
//! (lg-audio stems: signal processing, no trained model, so the separation is approximate),
//! writes each stem to the project's audio folder and puts them as subtracks of a summing stack
//! below the track, muting the original region. One undo step.

#[allow(unused_imports)]
use crate::menuscroll::{PopupFit as _, ResponseFit as _, UiFit as _};
use crate::app::App;
use lg_audio::stems::Stem;

pub const COMMANDS: &[&str] = &[
    "Stem Splitter…",
    "Stem Splitter Preset 1 (Acapella)",
    "Stem Splitter Preset 2 (Instrumental)",
    "Stem Splitter Preset 3 (Vocals + Instrumental)",
    "Stem Splitter Preset 4 (Vocals + Instruments + Drums)",
    "Stem Splitter Preset 5 (Vocals + Instruments + Drums + Bass)",
    "Stem Splitter Preset 6 (Drums)",
    "Stem Splitter Preset 7 (Separate all Stems)",
    "Stem Splitter Preset 8 (Drums, Individual Kit Pieces)",
];

const PRESETS: &[&str] = &["Acapella", "Instrumental", "Vocals + Instrumental", "Vocals + Instruments + Drums", "Vocals + Instruments + Drums + Bass", "Drums", "Separate all Stems", "Drums, Individual Kit Pieces"];

/// What the window shows: the region, the checked stems (main 6), kit pieces, submix.
#[derive(Clone)]
struct State {
    region: (usize, usize),
    checked: [bool; 6],
    kit: bool,
    submix: bool,
    /// The submix's More: unchecked stems left out of the submix (main 6).
    excluded: [bool; 6],
    preset: usize,
}

static OPEN: std::sync::Mutex<Option<State>> = std::sync::Mutex::new(None);

static USED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Stem Splitter has run (this session): the audio region menu shows it at the top.
pub fn used() -> bool {
    USED.load(std::sync::atomic::Ordering::Relaxed)
}

/// A Live Loops audio cell's Stem Splitter window: the cell and its checked stems.
static CELL: std::sync::Mutex<Option<((usize, usize), [bool; 4])>> = std::sync::Mutex::new(None);

/// The cell window's stems (Logic's: Vocals, Drums, Bass, Other, all checked at first).
pub const CELL_STEMS: [&str; 4] = ["Vocals", "Drums", "Bass", "Other"];

/// Which of the cell window's four stems a split stem goes to (Guitar and Piano into Other).
pub fn cell_stem(s: Stem) -> usize {
    match s {
        Stem::Vocals => 0,
        Stem::Drums | Stem::Kick | Stem::Snare | Stem::Tom | Stem::HiHat | Stem::Cymbal | Stem::DrumOther => 1,
        Stem::Bass => 2,
        _ => 3,
    }
}

/// The audio cell's shortcut menu Stem Splitter…: its window, every stem checked.
pub fn open_cell(app: &mut App, key: (usize, usize)) -> bool {
    if app.live_loops.cells.get(&key).is_none_or(|c| c.audio.is_none()) {
        return false;
    }
    *CELL.lock().unwrap() = Some((key, [true; 4]));
    true
}

/// Checks (headless): LG_STEMCELL_SNAP=1 shows the cell window.
pub fn snap_open() {
    *CELL.lock().unwrap() = Some(((0, 0), [true; 4]));
}

fn cell_window(app: &mut App, ctx: &egui::Context) {
    let Some((key, mut on)) = *CELL.lock().unwrap() else { return };
    let mut open = true;
    let mut go = false;
    egui::Window::new("Stem Splitter").id(egui::Id::new("stem-splitter-cell")).open(&mut open).collapsible(false).resizable(false).show(ctx, |ui| {
        for (k, n) in CELL_STEMS.iter().enumerate() {
            ui.checkbox(&mut on[k], *n);
        }
        ui.add_space(6.0);
        ui.set_min_width(220.0);
        ui.allocate_ui_with_layout(egui::vec2(ui.available_width(), 24.0), egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui.add_enabled(on.iter().any(|x| *x), egui::Button::new("Split")).clicked() {
                go = true;
            }
        });
    });
    if go {
        split_cell(app, key, on);
        open = false;
    }
    *CELL.lock().unwrap() = if open { Some((key, on)) } else { None };
}

/// Split: a summing stack under the cell's track, one audio subtrack per checked stem, each
/// with that stem in a cell of the same scene.
pub fn split_cell(app: &mut App, key: (usize, usize), on: [bool; 4]) -> bool {
    let Some(c) = app.live_loops.cells.get(&key).cloned() else { return false };
    let Some(file) = c.audio.clone() else { return false };
    let Some(samples) = crate::audio::load_audio(&file) else {
        app.tell("Couldn't read the cell's audio");
        return false;
    };
    let stems = lg_audio::stems::split(&samples, crate::audio::rate() as f32, false, &mut |_| {});
    let mut outs: Vec<Option<Vec<f32>>> = vec![None; 4];
    for (s, data) in stems {
        let k = cell_stem(s);
        if !on[k] {
            continue;
        }
        match &mut outs[k] {
            Some(v) => v.iter_mut().zip(&data).for_each(|(a, b)| *a += b),
            None => outs[k] = Some(data),
        }
    }
    let dir = match (&app.file, app.project.as_ref().and_then(|p| p.audio_dir.clone())) {
        (_, Some(d)) => d,
        (Some((alt, _)), None) => lg_core::project::package_of(alt).join("Media/Audio Files"),
        _ => std::env::var_os("HOME").map(std::path::PathBuf::from).unwrap_or_default().join(".local/share/bramble-studio/Stems"),
    };
    let _ = std::fs::create_dir_all(&dir);
    let mut files = Vec::new();
    for (k, data) in outs.iter().enumerate() {
        let Some(data) = data else { continue };
        let base = format!("{} {}", c.name.trim(), CELL_STEMS[k]);
        let mut path = dir.join(format!("{base}.wav"));
        let mut i = 1;
        while path.exists() {
            path = dir.join(format!("{base} {i}.wav"));
            i += 1;
        }
        if std::fs::write(&path, crate::audio::wav_bytes(data)).is_err() {
            app.tell("Couldn't write a stem");
            return false;
        }
        files.push((CELL_STEMS[k], base, path));
    }
    if files.is_empty() {
        return false;
    }
    crate::cellinsp::undoable(app, "Stem Splitter", |app| {
        app.checkpoint("Stem Splitter");
        let Some(p) = app.project.as_mut() else { return false };
        let depth = p.tracks.get(key.0).map_or(0, |t| t.extra.depth);
        let at = lg_core::arrange::group(&p.tracks, key.0).end;
        let n = files.len();
        for (i, (stem, _, _)) in files.iter().enumerate() {
            let mut nt = lg_core::Track::new(stem, lg_core::TrackKind::Audio);
            nt.extra.depth = depth;
            let Some(p) = app.project.as_mut() else { return false };
            p.tracks.insert(at + i, nt);
            app.programs.insert((at + i).min(app.programs.len()), 0);
            crate::cellbounce::insert_row(&mut app.live_loops, at + i);
        }
        for (i, (_, base, path)) in files.into_iter().enumerate() {
            let cell = crate::liveloops::Cell { name: base, audio: Some(path), length: c.length, looped: c.looped, ..Default::default() };
            app.live_loops.cells.insert((at + i, key.1), cell);
        }
        crate::trackarea::create_stack(app, lg_core::arrange::StackKind::Summing, (at..at + n).collect());
        app.after_edit();
        app.tell(format!("Stem Splitter: {n} stems"));
        true
    })
}

/// A preset's checked stems (Vocals, Drums, Bass, Guitar, Piano, Other), kit pieces, submix.
fn preset(k: usize) -> ([bool; 6], bool, bool) {
    match k {
        0 => ([true, false, false, false, false, false], false, false),
        1 => ([false; 6], false, true),
        2 => ([true, false, false, false, false, false], false, true),
        3 => ([true, true, false, false, false, false], false, true),
        4 => ([true, true, true, false, false, false], false, true),
        5 => ([false, true, false, false, false, false], false, false),
        6 => ([true; 6], false, false),
        _ => ([false, true, false, false, false, false], true, false),
    }
}

fn audio_region(app: &App) -> Option<(usize, usize)> {
    let sel = app.region_selection();
    if sel.len() != 1 {
        return None;
    }
    let (t, r) = sel[0];
    app.project.as_ref()?.tracks.get(t)?.regions.get(r)?.audio.as_ref()?;
    Some((t, r))
}

pub fn command(app: &mut App, name: &str) -> bool {
    let Some(i) = COMMANDS.iter().position(|c| *c == name) else { return false };
    let Some(region) = audio_region(app) else {
        app.tell("Stem Splitter works on one selected audio region");
        return true;
    };
    let p = if i == 0 { 3 } else { i - 1 };
    let (checked, kit, submix) = preset(p);
    let st = State { region, checked, kit, submix, excluded: [false; 6], preset: p };
    if i == 0 {
        *OPEN.lock().unwrap() = Some(st);
    } else {
        apply(app, &st);
    }
    true
}

pub fn window(app: &mut App, ctx: &egui::Context) {
    cell_window(app, ctx);
    let Some(mut st) = OPEN.lock().unwrap().clone() else { return };
    let mut open = true;
    let mut go = false;
    egui::Window::new("Stem Splitter").open(&mut open).collapsible(false).resizable(false).show(ctx, |ui| {
        egui::ComboBox::from_label("Preset").selected_text(PRESETS[st.preset]).show_ui(ui, |ui| {
            for (k, n) in PRESETS.iter().enumerate() {
                if ui.selectable_label(st.preset == k, *n).clicked() {
                    st.preset = k;
                    (st.checked, st.kit, st.submix) = preset(k);
                }
            }
        });
        for (k, s) in Stem::MAIN.iter().enumerate() {
            ui.checkbox(&mut st.checked[k], s.name());
        }
        ui.checkbox(&mut st.kit, "Individual Kit Pieces (Kick, Snare, Tom, Hi-Hat, Cymbal, Other)");
        let rest: Vec<&str> = Stem::MAIN.iter().enumerate().filter(|(k, _)| !st.checked[*k] && !st.excluded[*k]).map(|(_, s)| s.name()).collect();
        let unchecked: Vec<usize> = (0..6).filter(|k| !st.checked[*k]).collect();
        ui.horizontal(|ui| {
            ui.add_enabled_ui(unchecked.len() >= 2, |ui| {
                ui.checkbox(&mut st.submix, format!("Submix: {}", rest.join(" + ")));
                // More: which of the unchecked stems go into the submix
                ui.menu_button_fit("More…", |ui| {
                    for &k in &unchecked {
                        let mut inc = !st.excluded[k];
                        if ui.checkbox(&mut inc, Stem::MAIN[k].name()).changed() {
                            st.excluded[k] = !inc;
                        }
                    }
                });
            });
        });
        ui.label(egui::RichText::new("Separation by signal processing (no trained model): expect some bleed between stems.").size(11.0).weak());
        if ui.button("Apply").clicked() {
            go = true;
        }
    });
    if go {
        apply(app, &st);
        open = false;
    }
    *OPEN.lock().unwrap() = if open { Some(st) } else { None };
}

fn apply(app: &mut App, st: &State) {
    let (t, r) = st.region;
    let Some(rg) = app.project.as_ref().and_then(|p| p.tracks.get(t)).and_then(|tr| tr.regions.get(r)).cloned() else { return };
    let Some(a) = rg.audio.clone() else { return };
    let x = crate::audioedit::extras(app, t, r);
    let secs = crate::regionops::seconds_pub(app, rg.start, rg.start + rg.length);
    let (mut mode, mut flex, notes) = crate::flex::plan_for(app, t, &rg, &x);
    let aloop = crate::aloops::plan(app, &rg, &x, &mut mode, &mut flex);
    let plan = crate::audioedit::Plan { file: a.file.clone(), offset: x.offset, seconds: secs, gain_db: x.gain_db, fades: Default::default(), flex, reverse: x.reverse, mode, notes, params: crate::flex::params_for(app, t).0, keep_unvoiced: crate::flex::params_for(app, t).1, aloop };
    let Some(samples) = plan.render() else {
        app.tell("Couldn't read the region's audio");
        return;
    };
    let kit = st.kit && st.checked[1];
    let stems = lg_audio::stems::split(&samples, crate::audio::rate() as f32, kit, &mut |_| {});
    // which outputs: the checked stems (Drums as its kit pieces), and the submix of the rest
    let mut outs: Vec<(String, Vec<f32>)> = Vec::new();
    let mut sub: Option<Vec<f32>> = None;
    let mut sub_names = Vec::new();
    for (s, data) in stems {
        let main = match s {
            Stem::Kick | Stem::Snare | Stem::Tom | Stem::HiHat | Stem::Cymbal | Stem::DrumOther => 1,
            _ => Stem::MAIN.iter().position(|m| *m == s).unwrap_or(5),
        };
        if st.checked[main] {
            outs.push((s.name().to_string(), data));
        } else if st.submix && !st.excluded[main] {
            sub_names.push(s.name());
            match &mut sub {
                Some(v) => v.iter_mut().zip(&data).for_each(|(a, b)| *a += b),
                None => sub = Some(data),
            }
        }
    }
    if let Some(v) = sub {
        outs.push((sub_names.join(" + "), v));
    }
    if outs.is_empty() {
        app.tell("No stems chosen");
        return;
    }
    let dir = match (&app.file, app.project.as_ref().and_then(|p| p.audio_dir.clone())) {
        (_, Some(d)) => d,
        (Some((alt, _)), None) => lg_core::project::package_of(alt).join("Media/Audio Files"),
        _ => std::env::var_os("HOME").map(std::path::PathBuf::from).unwrap_or_default().join(".local/share/bramble-studio/Stems"),
    };
    let _ = std::fs::create_dir_all(&dir);
    app.checkpoint("Stem Splitter");
    USED.store(true, std::sync::atomic::Ordering::Relaxed);
    let depth = app.project.as_ref().map_or(0, |p| p.tracks[t].extra.depth);
    let mut new_tracks = Vec::new();
    for (n, data) in &outs {
        let base = format!("{} {}", rg.name.trim(), n);
        let mut path = dir.join(format!("{base}.wav"));
        let mut k = 1;
        while path.exists() {
            path = dir.join(format!("{base} {k}.wav"));
            k += 1;
        }
        if std::fs::write(&path, crate::audio::wav_bytes(data)).is_err() {
            app.tell("Couldn't write a stem");
            return;
        }
        let mut nt = lg_core::Track::new(n, lg_core::TrackKind::Audio);
        nt.extra.depth = depth;
        let mut reg = rg.clone();
        reg.name = base;
        reg.audio = Some(lg_core::project::AudioRef { file: path, seconds: data.len() as f64 / 2.0 / crate::audio::rate() as f64 });
        reg.muted = false;
        nt.regions.push(reg);
        new_tracks.push(nt);
    }
    let Some(p) = app.project.as_mut() else { return };
    p.tracks[t].regions[r].muted = true;
    let at = lg_core::arrange::group(&p.tracks, t).end;
    let n = new_tracks.len();
    for (i, nt) in new_tracks.into_iter().enumerate() {
        p.tracks.insert(at + i, nt);
        app.programs.insert((at + i).min(app.programs.len()), 0);
    }
    crate::trackarea::create_stack(app, lg_core::arrange::StackKind::Summing, (at..at + n).collect());
    app.after_edit();
    app.tell(format!("Stem Splitter: {n} stems"));
}

#[cfg(test)]
mod cell_tests {
    use super::*;
    #[test]
    fn cell_window_four_stems() {
        assert_eq!(CELL_STEMS, ["Vocals", "Drums", "Bass", "Other"]);
        assert_eq!(cell_stem(Stem::Guitar), 3);
        assert_eq!(cell_stem(Stem::Piano), 3);
        assert_eq!(cell_stem(Stem::Kick), 1);
        assert_eq!(cell_stem(Stem::Bass), 2);
    }
}
