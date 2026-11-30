//! Ultrabeat's Load Sample window: browse folders for audio files, Play loops the selected file
//! unprocessed, Up / Down Arrow step through the files (keeping the preview going), and
//! "Preview Sample in Ultrabeat Voice" swaps the sample into the current sound for the preview
//! (the whole voice processing and the channel strip's insert effects are heard); Cancel puts the
//! sound back as it was, Load takes the file.

use std::path::{Path, PathBuf};

use lg_synth::ultrabeat::{vid, Ultrabeat, O2_MODE, O2_ON};

use crate::app::App;
use crate::instwin;

pub const EXTENSIONS: &[&str] = &["wav", "aif", "aiff", "caf", "flac", "mp3"];
/// Key of the first sound pad.
const FIRST_KEY: u8 = 36;

#[derive(Clone)]
struct Backup {
    v: usize,
    layers: Vec<(Vec<f32>, f32)>,
    name: String,
    reference: String,
    on: f32,
    mode: f32,
}

#[derive(Clone, Default)]
pub struct State {
    pub open: bool,
    dir: PathBuf,
    sel: Option<PathBuf>,
    in_voice: bool,
    backup: Option<Backup>,
}

fn sid(t: usize) -> egui::Id {
    egui::Id::unique(("ub-load-sample", t))
}

pub fn state(ctx: &egui::Context, t: usize) -> State {
    ctx.data(|d| d.get_temp::<State>(sid(t))).unwrap_or_default()
}

fn put(ctx: &egui::Context, t: usize, s: State) {
    ctx.data_mut(|d| d.insert_temp(sid(t), s));
}

/// Opens the window, in the folder of `start` (the sound's current file) when it has one.
pub fn open(ctx: &egui::Context, t: usize, start: Option<PathBuf>) {
    let dir = start.as_ref().and_then(|p| p.parent().map(|d| d.to_path_buf())).filter(|d| d.is_dir()).unwrap_or_else(|| std::env::var_os("HOME").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("/")));
    put(ctx, t, State { open: true, dir, sel: start.filter(|p| p.is_file()), in_voice: false, backup: None });
}

pub fn is_audio(p: &Path) -> bool {
    p.extension().map(|e| EXTENSIONS.contains(&e.to_string_lossy().to_lowercase().as_str())).unwrap_or(false)
}

/// The folders and audio files in `dir`, sorted by name (hidden entries left out).
pub fn list(dir: &Path) -> (Vec<PathBuf>, Vec<PathBuf>) {
    let mut dirs = Vec::new();
    let mut files = Vec::new();
    if let Ok(rd) = std::fs::read_dir(dir) {
        for e in rd.flatten() {
            let p = e.path();
            if e.file_name().to_string_lossy().starts_with('.') {
                continue;
            }
            if p.is_dir() {
                dirs.push(p);
            } else if is_audio(&p) {
                files.push(p);
            }
        }
    }
    let key = |p: &PathBuf| p.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
    dirs.sort_by_key(key);
    files.sort_by_key(key);
    (dirs, files)
}

/// The file `delta` (+1 Down, -1 Up) steps from `cur` in `files` (the first or last when none is
/// selected yet); None at either end of the list.
pub fn step(files: &[PathBuf], cur: Option<&Path>, delta: i32) -> Option<usize> {
    if files.is_empty() {
        return None;
    }
    match cur.and_then(|c| files.iter().position(|f| f == c)) {
        Some(i) => {
            let n = i as i32 + delta;
            (n >= 0 && (n as usize) < files.len()).then_some(n as usize)
        }
        None => Some(if delta >= 0 { 0 } else { files.len() - 1 }),
    }
}

/// The layer a multilayer sound plays when previewed: always at a fixed velocity of 75 percent.
pub fn preview_layer(layers: usize) -> usize {
    if layers < 2 { 0 } else { ((0.75 * (layers - 1) as f32).round() as usize).min(layers - 1) }
}

fn preview_id(p: &Path) -> String {
    format!("ub-load:{}", p.display())
}

/// Puts the sound back as the voice preview found it.
fn restore(app: &mut App, t: usize, st: &mut State) {
    if let Some(b) = st.backup.take() {
        instwin::with_inst::<Ultrabeat, _>(app, t, |u| u.set_layers(b.v, b.layers.clone(), &b.name, &b.reference));
        instwin::set_params(app, t, &[(vid(b.v, O2_ON), b.on), (vid(b.v, O2_MODE), b.mode)]);
    }
}

/// Swaps `file` into the selected sound for the preview (the first time remembering what was
/// there) and plays the sound's pad.
fn voice_preview(app: &mut App, t: usize, st: &mut State, file: &Path) {
    let Ok(au) = lg_synth::wav::read_audio(file) else {
        app.tell(format!("Couldn't read {}", file.display()));
        return;
    };
    let layer = lg_synth::ultrabeat_import::mono_of(&au);
    let name = file.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
    let v = instwin::with_inst::<Ultrabeat, _>(app, t, |u| {
        let v = u.selected();
        if st.backup.is_none() {
            let p = u.voice_params(v);
            st.backup = Some(Backup { v, layers: u.layers_of(v), name: u.sample_name(v).unwrap_or("").to_string(), reference: u.sample_ref(v), on: p[O2_ON as usize], mode: p[O2_MODE as usize] });
        }
        u.set_layers(v, vec![(layer.data.clone(), layer.rate)], &name, "");
        v
    });
    let Some(v) = v else { return };
    instwin::set_params(app, t, &[(vid(v, O2_ON), 1.0), (vid(v, O2_MODE), 1.0)]);
    let key = FIRST_KEY + v as u8;
    if let Ok(mut e) = app.engine.lock() {
        e.live_note(t, key, 0);
        e.live_note(t, key, 100);
    }
}

fn start(app: &mut App, t: usize, st: &mut State, file: &Path) {
    if st.in_voice {
        app.preview.stop();
        voice_preview(app, t, st, file);
    } else {
        // (unprocessed, looped)
        let id = preview_id(file);
        let now = app.ctx.input(|i| i.time);
        if app.preview.is_playing(&id, now) {
            return;
        }
        crate::preview::toggle(app, &id, file, 1.0, None, true);
    }
}

fn playing(app: &App, st: &State) -> bool {
    let now = app.ctx.input(|i| i.time);
    st.sel.as_ref().is_some_and(|f| app.preview.is_playing(&preview_id(f), now))
}

/// Draws the window; returns the file Load chose.
pub fn show(app: &mut App, ctx: &egui::Context, t: usize) -> Option<PathBuf> {
    let mut st = state(ctx, t);
    if !st.open {
        return None;
    }
    let (dirs, files) = list(&st.dir);
    let mut chosen = None;
    let mut close = false;
    let was_playing = playing(app, &st);
    let mut pick: Option<PathBuf> = None;
    let mut open_win = true;
    let (up, down) = ctx.input_mut(|i| (i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowUp), i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowDown)));
    for (pressed, d) in [(up, -1), (down, 1)] {
        if pressed {
            if let Some(i) = step(&files, st.sel.as_deref(), d) {
                pick = Some(files[i].clone());
            }
        }
    }
    egui::Window::new("Load Sample").id(egui::Id::unique(("ub-load-win", t))).open(&mut open_win).collapsible(false).default_size([420.0, 380.0]).show(ctx, |ui| {
        ui.horizontal(|ui| {
            if ui.button("Up").on_hover_text("The enclosing folder").clicked() {
                if let Some(p) = st.dir.parent() {
                    st.dir = p.to_path_buf();
                }
            }
            ui.label(st.dir.display().to_string());
        });
        egui::ScrollArea::vertical().max_height(250.0).show(ui, |ui| {
            for d in &dirs {
                let n = d.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
                if ui.selectable_label(false, format!("{n}/")).clicked() {
                    st.dir = d.clone();
                }
            }
            for f in &files {
                let n = f.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
                let r = ui.selectable_label(st.sel.as_deref() == Some(f.as_path()), n);
                if r.clicked() {
                    pick = Some(f.clone());
                }
                if r.double_clicked() {
                    chosen = Some(f.clone());
                }
            }
        });
        ui.separator();
        ui.horizontal(|ui| {
            let label = if was_playing { "Stop" } else { "Play" };
            if ui.add_enabled(st.sel.is_some(), egui::Button::new(label)).clicked() {
                if let Some(f) = st.sel.clone() {
                    if was_playing {
                        app.preview.stop();
                    } else {
                        start(app, t, &mut st, &f);
                    }
                }
            }
            let mut on = st.in_voice;
            if ui.checkbox(&mut on, "Preview Sample in Ultrabeat Voice").changed() {
                st.in_voice = on;
                if !on {
                    restore(app, t, &mut st);
                }
            }
        });
        ui.horizontal(|ui| {
            if ui.add_enabled(st.sel.is_some(), egui::Button::new("Load")).clicked() {
                chosen = st.sel.clone();
            }
            if ui.button("Cancel").clicked() {
                close = true;
            }
        });
    });
    if !open_win {
        close = true;
    }
    if let Some(f) = pick {
        st.sel = Some(f.clone());
        // (stepping while previewing keeps previewing)
        if was_playing || (st.in_voice && st.backup.is_some()) {
            app.preview.stop();
            start(app, t, &mut st, &f);
        }
    }
    if chosen.is_some() || close {
        app.preview.stop();
        restore(app, t, &mut st);
        st.open = false;
    }
    put(ctx, t, st);
    chosen
}

#[cfg(test)]
mod tests {
    use super::*;

    fn files() -> Vec<PathBuf> {
        ["a.wav", "b.wav", "c.wav"].iter().map(PathBuf::from).collect()
    }

    #[test]
    fn arrows_step_through_the_files_and_stop_at_the_ends() {
        let f = files();
        assert_eq!(step(&f, Some(Path::new("a.wav")), 1), Some(1));
        assert_eq!(step(&f, Some(Path::new("c.wav")), 1), None);
        assert_eq!(step(&f, Some(Path::new("a.wav")), -1), None);
        assert_eq!(step(&f, Some(Path::new("c.wav")), -1), Some(1));
        assert_eq!(step(&f, None, 1), Some(0));
        assert_eq!(step(&f, None, -1), Some(2));
        assert_eq!(step(&[], None, 1), None);
    }

    #[test]
    fn multilayer_previews_play_the_layer_at_75_percent() {
        assert_eq!(preview_layer(1), 0);
        assert_eq!(preview_layer(5), 3);
        assert_eq!(preview_layer(2), 1);
    }

    #[test]
    fn listing_keeps_folders_and_audio_only() {
        let d = std::env::temp_dir().join(format!("ub-load-test-{}", std::process::id()));
        std::fs::create_dir_all(d.join("sub")).unwrap();
        std::fs::write(d.join("b.WAV"), b"x").unwrap();
        std::fs::write(d.join("a.aif"), b"x").unwrap();
        std::fs::write(d.join("note.txt"), b"x").unwrap();
        std::fs::write(d.join(".hidden.wav"), b"x").unwrap();
        let (dirs, files) = list(&d);
        assert_eq!(dirs.len(), 1);
        let names: Vec<String> = files.iter().map(|f| f.file_name().unwrap().to_string_lossy().to_string()).collect();
        assert_eq!(names, vec!["a.aif", "b.WAV"]);
        std::fs::remove_dir_all(&d).ok();
    }
}
