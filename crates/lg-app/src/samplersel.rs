//! The Sampler File Selector (Zone ▸ Load Audio File…): a browser for audio files with an
//! Options button (lower left) that shows or hides the checkboxes Hide used audio files and
//! Preview audio file in Sampler Instrument and the Play button (lower right, a loop that reads
//! Stop while playing). The Down / Up Arrow keys step through the files, auditioning each.
//! With the preview option on, the chosen file is swapped into the selected zone for as long as
//! the dialog is open, so MIDI notes play it through the whole synth; Cancel puts the zone back.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

use egui::{vec2, Color32};
use lg_synth::sampler_doc::{Drop, ZoneDoc};

use crate::app::App;
use crate::instwin;
use crate::look;

static OPTIONS_SHOWN: AtomicBool = AtomicBool::new(false);
static HIDE_USED: AtomicBool = AtomicBool::new(false);
static PREVIEW_IN_INST: AtomicBool = AtomicBool::new(false);

pub const AUDIO_EXT: &[&str] = &["wav", "aif", "aiff", "caf", "flac"];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
    /// Load into this zone (a number past the zones makes a new one).
    Zone(usize),
    /// Add the chosen files as zones (to this group, or by the chromatic map).
    Zones(Option<usize>),
}

#[derive(Clone, Debug)]
pub struct Selector {
    pub dir: PathBuf,
    pub sel: Vec<PathBuf>,
    pub target: Target,
    entries: Vec<(PathBuf, bool)>,
    listed: Option<PathBuf>,
    /// The zone as it was before a preview swapped a file in.
    backup: Option<(usize, ZoneDoc)>,
    playing: Option<PathBuf>,
}

impl Selector {
    pub fn new(target: Target, dir: PathBuf) -> Selector {
        Selector { dir, sel: Vec::new(), target, entries: Vec::new(), listed: None, backup: None, playing: None }
    }
    pub fn options_shown() -> bool {
        OPTIONS_SHOWN.load(Ordering::Relaxed)
    }
    pub fn hide_used() -> bool {
        HIDE_USED.load(Ordering::Relaxed)
    }
    pub fn preview_in_instrument() -> bool {
        PREVIEW_IN_INST.load(Ordering::Relaxed)
    }
    /// The files and folders of `dir`: folders first, audio files after, by name.
    pub fn list(dir: &Path) -> Vec<(PathBuf, bool)> {
        let mut out: Vec<(PathBuf, bool)> = std::fs::read_dir(dir)
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|e| {
                let p = e.path();
                let name = p.file_name()?.to_string_lossy().into_owned();
                if name.starts_with('.') {
                    return None;
                }
                let is_dir = p.is_dir();
                (is_dir || p.extension().is_some_and(|x| AUDIO_EXT.contains(&x.to_string_lossy().to_ascii_lowercase().as_str()))).then_some((p, is_dir))
            })
            .collect();
        out.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.file_name().map(|s| s.to_ascii_lowercase()).cmp(&b.0.file_name().map(|s| s.to_ascii_lowercase()))));
        out
    }
    /// The file `by` steps from `cur` (Down Arrow is +1) among the files shown; none: the first.
    pub fn step(files: &[PathBuf], cur: Option<&Path>, by: i32) -> Option<PathBuf> {
        if files.is_empty() {
            return None;
        }
        let at = cur.and_then(|c| files.iter().position(|p| p == c));
        let i = match at {
            Some(i) => (i as i32 + by).clamp(0, files.len() as i32 - 1) as usize,
            None => if by >= 0 { 0 } else { files.len() - 1 },
        };
        Some(files[i].clone())
    }
    fn files_shown(&self, used: &HashSet<PathBuf>) -> Vec<PathBuf> {
        self.entries.iter().filter(|e| !e.1).map(|e| e.0.clone()).filter(|p| !(Self::hide_used() && used.contains(p))).collect()
    }
}

/// Opens the selector for a Load Audio File command.
pub fn open(app: &mut App, target: Target) {
    let dir = app.inst.sampler.last_audio_dir.clone().filter(|d| d.is_dir()).unwrap_or_else(|| {
        let s = crate::samplerwin::samples_dir();
        if s.is_dir() { s } else { std::env::var_os("HOME").map(PathBuf::from).unwrap_or_default() }
    });
    app.inst.sampler.selector = Some(Selector::new(target, dir));
}

fn restore(app: &mut App, t: usize, id: u64, sel: &mut Selector) {
    if let Some((z, zd)) = sel.backup.take() {
        if let Some(d) = app.inst.docs.get_mut(&id)
            && z < d.zones.len()
        {
            d.zones[z] = zd;
        }
        instwin::bump(app, t);
    }
}

fn audition(app: &mut App, sel: &mut Selector, p: &Path) {
    app.preview.stop();
    crate::preview::toggle(app, &format!("sampler-selector:{}", p.display()), p, 1.0, None, true);
    sel.playing = Some(p.to_path_buf());
}

/// Swaps `p` into the target zone (the preview option), keeping the zone to put back.
fn swap_in(app: &mut App, t: usize, id: u64, sel: &mut Selector, p: &Path) {
    let Target::Zone(z) = sel.target else { return };
    let Some(d) = app.inst.docs.get_mut(&id) else { return };
    if z >= d.zones.len() {
        return;
    }
    if sel.backup.is_none() {
        sel.backup = Some((z, d.zones[z].clone()));
    }
    let keep = sel.backup.as_ref().map(|b| b.1.clone());
    if let Some(k) = keep {
        d.zones[z] = k;
    }
    if d.load_into(z, p).is_ok() {
        instwin::bump(app, t);
    }
}

/// Draws the selector (call every frame; does nothing when it is closed).
pub fn show(app: &mut App, ctx: &egui::Context, t: usize) {
    let Some(mut sel) = app.inst.sampler.selector.take() else { return };
    let Some(id) = instwin::track_id(app, t) else { return };
    let used: HashSet<PathBuf> = app.inst.docs.get(&id).map(|d| d.zones.iter().filter_map(|z| z.file.clone()).collect()).unwrap_or_default();
    if sel.listed.as_ref() != Some(&sel.dir) {
        sel.entries = Selector::list(&sel.dir);
        sel.listed = Some(sel.dir.clone());
    }
    let multi = matches!(sel.target, Target::Zones(_));
    let mut open = true;
    let mut done: Option<bool> = None; // Some(true) Open, Some(false) Cancel
    let mut changed: Option<PathBuf> = None;
    let mut go_dir: Option<PathBuf> = None;
    let mut toggle_play = false;
    let now = ctx.input(|i| i.time);
    let playing = sel.playing.as_ref().is_some_and(|p| app.preview.is_playing(&format!("sampler-selector:{}", p.display()), now));
    // Down / Up Arrow step through the files
    let shown = sel.files_shown(&used);
    let key = ctx.input(|i| (i.key_pressed(egui::Key::ArrowDown), i.key_pressed(egui::Key::ArrowUp)));
    if key.0 || key.1 {
        if let Some(p) = Selector::step(&shown, sel.sel.last().map(PathBuf::as_path), if key.0 { 1 } else { -1 }) {
            changed = Some(p);
        }
    }
    egui::Window::new("Sampler File Selector").id(egui::Id::new(("sampler-selector", t))).open(&mut open).collapsible(false).default_size(vec2(520.0, 420.0)).show(ctx, |ui| {
        ui.horizontal(|ui| {
            if ui.button("↑").on_hover_text("Parent folder").clicked() {
                go_dir = sel.dir.parent().map(Path::to_path_buf);
            }
            ui.label(egui::RichText::new(sel.dir.display().to_string()).size(11.0).color(look::text_dim()));
        });
        egui::ScrollArea::vertical().auto_shrink([false, false]).max_height(ui.available_height() - 34.0).show(ui, |ui| {
            for (p, is_dir) in sel.entries.clone() {
                let name = p.file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
                if is_dir {
                    if ui.selectable_label(false, format!("▸ {name}")).double_clicked() {
                        go_dir = Some(p);
                    }
                    continue;
                }
                let is_used = used.contains(&p);
                if Selector::hide_used() && is_used {
                    // Hide used audio files: names of files the instrument already uses are dimmed
                    ui.add(egui::Label::new(egui::RichText::new(&name).color(Color32::from_gray(0x70))));
                    continue;
                }
                let on = sel.sel.contains(&p);
                let r = ui.selectable_label(on, name);
                if r.clicked() {
                    let m = ui.input(|i| i.modifiers);
                    if multi && (m.command || m.shift) {
                        if on {
                            sel.sel.retain(|x| *x != p);
                        } else {
                            sel.sel.push(p.clone());
                        }
                    } else {
                        sel.sel = vec![p.clone()];
                    }
                    changed = Some(p.clone());
                }
                if r.double_clicked() {
                    done = Some(true);
                }
            }
        });
        ui.horizontal(|ui| {
            let shown_opts = Selector::options_shown();
            if ui.selectable_label(shown_opts, "Options").on_hover_text("Show or hide the options and the Play button").clicked() {
                OPTIONS_SHOWN.store(!shown_opts, Ordering::Relaxed);
            }
            if shown_opts {
                let mut h = Selector::hide_used();
                if ui.checkbox(&mut h, "Hide used audio files").changed() {
                    HIDE_USED.store(h, Ordering::Relaxed);
                }
                let mut p = Selector::preview_in_instrument();
                if ui.checkbox(&mut p, "Preview audio file in Sampler Instrument").changed() {
                    PREVIEW_IN_INST.store(p, Ordering::Relaxed);
                    if p && let Some(f) = sel.sel.last().cloned() {
                        changed = Some(f);
                    }
                }
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.add_enabled(!sel.sel.is_empty(), egui::Button::new("Open")).clicked() {
                    done = Some(true);
                }
                if ui.button("Cancel").clicked() {
                    done = Some(false);
                }
                if shown_opts && ui.add_enabled(!sel.sel.is_empty(), egui::Button::new(if playing { "Stop" } else { "Play" })).clicked() {
                    toggle_play = true;
                }
            });
        });
    });
    if !open {
        done = Some(false);
    }
    if let Some(d) = go_dir {
        sel.dir = d;
    }
    if let Some(p) = changed {
        if !sel.sel.contains(&p) {
            sel.sel = vec![p.clone()];
        }
        audition(app, &mut sel, &p);
        if Selector::preview_in_instrument() {
            swap_in(app, t, id, &mut sel, &p);
        }
    }
    if toggle_play && let Some(p) = sel.sel.last().cloned() {
        if playing {
            app.preview.stop();
            sel.playing = None;
        } else {
            audition(app, &mut sel, &p);
        }
    }
    match done {
        Some(ok) => {
            app.preview.stop();
            restore(app, t, id, &mut sel);
            app.inst.sampler.last_audio_dir = Some(sel.dir.clone());
            if ok && !sel.sel.is_empty() {
                instwin::checkpoint(app, t, "Load Audio File");
                let focus_group = app.inst.sampler.focus_group;
                let paths = sel.sel.clone();
                let mut new_sel = None;
                let mut err = None;
                if let Some(d) = app.inst.docs.get_mut(&id) {
                    match sel.target {
                        Target::Zone(z) => {
                            let z = if z >= d.zones.len() {
                                let nz = d.new_zone(focus_group);
                                new_sel = Some(vec![nz]);
                                nz
                            } else {
                                z
                            };
                            if let Err(e) = d.load_into(z, &paths[0]) {
                                err = Some(format!("Couldn't load {}: {e}", paths[0].display()));
                            }
                        }
                        Target::Zones(g) => {
                            new_sel = Some(d.add_files(&paths, g.map(Drop::Group).unwrap_or(Drop::Chromatic)));
                        }
                    }
                }
                if let Some(zs) = new_sel {
                    app.inst.sampler.focus_zone = zs.first().copied();
                    app.inst.sampler.sel_zones = zs;
                }
                if let Some(e) = err {
                    app.tell(e);
                }
                instwin::bump(app, t);
            }
        }
        None => app.inst.sampler.selector = Some(sel),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn down_arrow_steps_through_files() {
        let f: Vec<PathBuf> = ["a.wav", "b.wav", "c.wav"].iter().map(PathBuf::from).collect();
        assert_eq!(Selector::step(&f, None, 1), Some(PathBuf::from("a.wav")));
        assert_eq!(Selector::step(&f, Some(Path::new("a.wav")), 1), Some(PathBuf::from("b.wav")));
        assert_eq!(Selector::step(&f, Some(Path::new("c.wav")), 1), Some(PathBuf::from("c.wav")));
        assert_eq!(Selector::step(&f, Some(Path::new("b.wav")), -1), Some(PathBuf::from("a.wav")));
        assert_eq!(Selector::step(&[], None, 1), None);
    }

    #[test]
    fn listing_has_folders_first_and_audio_only() {
        let d = std::env::temp_dir().join(format!("bs-sel-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("zdir")).unwrap();
        for n in ["b.wav", "A.aif", "notes.txt", ".hidden.wav"] {
            std::fs::write(d.join(n), b"x").unwrap();
        }
        let l = Selector::list(&d);
        let names: Vec<String> = l.iter().map(|e| e.0.file_name().unwrap().to_string_lossy().into_owned()).collect();
        assert_eq!(names, ["zdir", "A.aif", "b.wav"]);
        let _ = std::fs::remove_dir_all(&d);
    }
}
