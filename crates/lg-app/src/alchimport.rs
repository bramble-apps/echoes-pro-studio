//! Alchemy's Import browser, as Logic's: it covers the window below the Name bar. At the top the
//! path navigator (click a folder name to go there), the star (adds the selected files or folder
//! to Favorites), Parent Folder, the search field with its clear and search buttons, and the X
//! (closes, cancelling). Columns: Locations (Places — Alchemy Samples, Samples, Sampler — then
//! Drives and Favorites), the folder's folders and audio files (Command-click toggles, Shift-click
//! a range, double-click adds to the Dropzone), and the Dropzone (files gathered from several
//! places; drag to reorder; Control-click: Delete, Move to New RR Group). At the bottom the
//! Analysis Mode buttons (Additive, Spectral, Add+Spec, Formant, Granular, Sampler), Mapping
//! (Pitch / Drum), Preview (a click previews the file), Cancel and Import (the Dropzone's files
//! when it has any, else the selection). The mode chosen stays for the next import.

#[allow(unused_imports)]
use crate::menuscroll::{PopupFit as _, ResponseFit as _, UiFit as _};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use egui::{pos2, vec2, Align2, Color32, Rect, Sense, Stroke};

use crate::alchemyrack::{self as rack, BLUE};
use crate::look;
use crate::synthui::{rgb, Pane};

pub const M_ADD: usize = 0;
pub const M_SPEC: usize = 1;
pub const M_ADDSPEC: usize = 2;
pub const M_GRAN: usize = 3;
pub const M_SAMP: usize = 4;
pub const AUDIO_EXT: &[&str] = &["wav", "wave", "aif", "aiff", "caf", "flac"];

/// What the import is for: a source (by the analysis mode), a new zone group, zones added to a
/// group, or a zone's sample exchanged.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Purpose {
    #[default]
    Source,
    Group,
    AddZone(usize),
    Exchange(usize, usize),
}

/// The files to import and how.
#[derive(Clone, Debug, Default)]
pub struct Request {
    pub src: usize,
    pub purpose: Purpose,
    /// The files, by round-robin group (one group unless Move to New RR Group was used).
    pub groups: Vec<Vec<PathBuf>>,
    pub mode: usize,
    /// Formant analysis asked for (the Analyzed formant section's shape).
    #[allow(dead_code)]
    pub formant: bool,
    pub drum: bool,
    /// Max Size: how many samples of an EXS instrument are imported.
    pub max_size: lg_synth::alchemy_maxsize::MaxSize,
}

#[derive(Clone, Debug, Default)]
pub struct ImpUi {
    /// The Max Size menu (EXS instruments).
    pub max_size: lg_synth::alchemy_maxsize::MaxSize,
    pub open: bool,
    pub src: usize,
    pub purpose: Purpose,
    pub dir: Option<PathBuf>,
    pub sel: Vec<PathBuf>,
    /// The Dropzone: (file, round-robin group).
    pub drop: Vec<(PathBuf, usize)>,
    pub drop_sel: Vec<usize>,
    pub typed: String,
    pub search: String,
    pub preview: bool,
    pub drag: Option<usize>,
    pub pending: Option<Request>,
}

/// The analysis mode (and Formant, Mapping) last used: the next import starts there. A new
/// instance starts at Spectral with Formant on.
static LAST: Mutex<Option<(usize, bool, bool)>> = Mutex::new(None);

pub fn last_mode() -> (usize, bool, bool) {
    LAST.lock().map(|g| g.unwrap_or((M_SPEC, true, false))).unwrap_or((M_SPEC, true, false))
}

pub fn set_mode(mode: usize, formant: bool, drum: bool) {
    if let Ok(mut g) = LAST.lock() {
        *g = Some((mode, formant, drum));
    }
}

fn home() -> PathBuf {
    std::env::var_os("HOME").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("/"))
}

/// Places: Studio's Alchemy Samples, the user's Samples and Sampler instrument folders.
pub fn places() -> Vec<(String, PathBuf)> {
    let studio = crate::pluginwin::settings_dir("Alchemy").and_then(|d| d.parent().and_then(|p| p.parent()).map(|p| p.to_path_buf())).unwrap_or_else(home);
    let mut v = vec![("Alchemy Samples".into(), studio.join("Alchemy Samples")), ("Samples".into(), home().join("Music").join("Samples")), ("Sampler".into(), studio.join("plug-in-settings").join("Sampler"))];
    // (the imported Apple sound library's Alchemy Samples: soundimport.rs)
    v.extend(crate::soundimport::alchemy_places());
    v
}

/// Drives: the file system root, home and mounted volumes.
pub fn drives() -> Vec<(String, PathBuf)> {
    let mut v = vec![("Computer".to_string(), PathBuf::from("/")), ("Home".to_string(), home())];
    for base in ["/media", "/run/media", "/mnt"] {
        let user = std::env::var("USER").unwrap_or_default();
        for d in [PathBuf::from(base).join(&user), PathBuf::from(base)] {
            for e in std::fs::read_dir(&d).into_iter().flatten().flatten() {
                let p = e.path();
                if p.is_dir() && !v.iter().any(|x| x.1 == p) && p.file_name().is_some_and(|n| n != user.as_str()) {
                    v.push((p.file_name().unwrap_or_default().to_string_lossy().into_owned(), p));
                }
            }
        }
    }
    v
}

fn fav_path() -> Option<PathBuf> {
    Some(crate::pluginwin::settings_dir("Alchemy")?.join("Import Favorites.txt"))
}

pub fn favorites() -> Vec<PathBuf> {
    fav_path().and_then(|p| std::fs::read_to_string(p).ok()).map(|t| t.lines().filter(|l| !l.is_empty()).map(PathBuf::from).collect()).unwrap_or_default()
}

pub fn add_favorites(paths: &[PathBuf]) {
    let mut f = favorites();
    for p in paths {
        if !f.contains(p) {
            f.push(p.clone());
        }
    }
    if let Some(fp) = fav_path() {
        if let Some(d) = fp.parent() {
            let _ = std::fs::create_dir_all(d);
        }
        let _ = std::fs::write(fp, f.iter().map(|p| p.to_string_lossy().into_owned()).collect::<Vec<_>>().join("\n"));
    }
}

/// An EXS instrument (Alchemy imports its samples, limited by Max Size).
/// (Sampler instruments: Logic's .exs, and the .sfz files Studio's Auto Sampler and Sampler save.)
pub fn is_exs(p: &Path) -> bool {
    p.extension().is_some_and(|e| e.eq_ignore_ascii_case("exs") || e.eq_ignore_ascii_case("sfz"))
}

/// An SFZ instrument's regions as velocity layers (lowest first): each region's sample path
/// (with the file's default_path) and root key.
pub fn sfz_layers(text: &str) -> Vec<Vec<(String, u8)>> {
    let mut default_path = String::new();
    let mut layers: std::collections::BTreeMap<u8, Vec<(String, u8)>> = std::collections::BTreeMap::new();
    // (a header's opcodes may follow on the next lines: the header holds until the next one)
    let mut cur = String::new();
    for line in text.lines().map(|l| l.split("//").next().unwrap_or("").trim()) {
        for part in line.split('<').filter(|x| !x.is_empty()) {
            let (head, body) = match part.split_once('>') {
                Some((h, b)) => {
                    cur = h.to_string();
                    (cur.as_str(), b)
                }
                None => (cur.as_str(), part),
            };
            let kv: std::collections::HashMap<&str, &str> = body.split_whitespace().filter_map(|t| t.split_once('=')).collect();
            if head == "control" {
                if let Some(d) = kv.get("default_path") {
                    default_path = d.to_string();
                }
            } else if head == "region" {
                let Some(sample) = kv.get("sample") else { continue };
                let root = kv.get("pitch_keycenter").and_then(|v| v.parse().ok()).unwrap_or(60);
                let hivel = kv.get("hivel").and_then(|v| v.parse().ok()).unwrap_or(127);
                layers.entry(hivel).or_default().push((format!("{default_path}{sample}"), root));
            }
        }
    }
    layers.into_values().collect()
}

fn sfz_import_files(path: &Path) -> Vec<Vec<lg_synth::alchemy_zones::ImportFile>> {
    let Ok(text) = std::fs::read_to_string(path) else { return Vec::new() };
    let base = path.parent().unwrap_or(Path::new("."));
    sfz_layers(&text)
        .into_iter()
        .map(|layer| {
            layer.into_iter().filter_map(|(rel, root)| {
                let p = base.join(rel.trim_start_matches("./"));
                let a = lg_synth::wav::read_audio(&p).ok()?;
                let mut f = crate::alchemywin::zone_file(&p, &a);
                f.root = Some(root);
                Some(f)
            }).collect::<Vec<_>>()
        })
        .filter(|v| !v.is_empty())
        .collect()
}

/// The ImportFiles an EXS instrument gives under a Max Size: its zones' audio with each zone's
/// root key, grouped by velocity layer (more than one group imports as round-robin groups).
pub fn exs_import_files(path: &Path, max: lg_synth::alchemy_maxsize::MaxSize) -> Vec<Vec<lg_synth::alchemy_zones::ImportFile>> {
    if path.extension().is_some_and(|e| e.eq_ignore_ascii_case("sfz")) {
        return sfz_import_files(path);
    }
    let Some((inst, found)) = lg_synth::sampler::Sampler::exs_files(path) else { return Vec::new() };
    let mut cache: std::collections::HashMap<usize, Option<lg_synth::wav::Audio>> = std::collections::HashMap::new();
    let mut out = Vec::new();
    for layer in lg_synth::alchemy_maxsize::select(&inst.zones, max) {
        let mut files = Vec::new();
        for zi in layer {
            let z = &inst.zones[zi];
            let si = z.sample.max(0) as usize;
            let Some(p) = found.get(si).cloned().flatten() else { continue };
            let a = cache.entry(si).or_insert_with(|| lg_synth::wav::read_audio(&p).ok());
            if let Some(a) = a {
                let mut f = crate::alchemywin::zone_file(&p, a);
                f.root = Some(z.root);
                if !z.name.is_empty() {
                    f.name = z.name.clone();
                }
                files.push(f);
            }
        }
        if !files.is_empty() {
            out.push(files);
        }
    }
    out
}

pub fn is_audio(p: &Path) -> bool {
    p.extension().is_some_and(|e| AUDIO_EXT.contains(&e.to_string_lossy().to_lowercase().as_str()))
}

/// A folder's sub-folders and audio files (hidden ones left out), folders first; `search`
/// filters by name.
pub fn listing(dir: &Path, search: &str) -> Vec<PathBuf> {
    let q = search.to_lowercase();
    let mut v: Vec<PathBuf> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| !p.file_name().is_some_and(|n| n.to_string_lossy().starts_with('.')))
        .filter(|p| p.is_dir() || is_audio(p) || is_exs(p))
        .filter(|p| q.is_empty() || p.file_name().is_some_and(|n| n.to_string_lossy().to_lowercase().contains(&q)))
        .collect();
    v.sort_by_key(|p| (!p.is_dir(), p.file_name().map(|n| n.to_string_lossy().to_lowercase())));
    v
}

/// The Dropzone's files in order, split into their round-robin groups.
pub fn rr_groups(drop: &[(PathBuf, usize)]) -> Vec<Vec<PathBuf>> {
    let mut ids: Vec<usize> = drop.iter().map(|d| d.1).collect();
    ids.sort_unstable();
    ids.dedup();
    ids.iter().map(|g| drop.iter().filter(|d| d.1 == *g).map(|d| d.0.clone()).collect()).collect()
}

/// Move to New RR Group: the chosen Dropzone files go to a new round-robin group.
pub fn move_to_new_rr(drop: &mut [(PathBuf, usize)], sel: &[usize]) {
    let next = drop.iter().map(|d| d.1).max().map(|m| m + 1).unwrap_or(0);
    for &i in sel {
        if let Some(d) = drop.get_mut(i) {
            d.1 = next;
        }
    }
}

impl ImpUi {
    pub fn open_for(&mut self, src: usize, purpose: Purpose) {
        self.open = true;
        self.src = src;
        self.purpose = purpose;
        self.sel.clear();
        self.drop.clear();
        self.drop_sel.clear();
        if self.dir.is_none() {
            self.dir = Some(home());
        }
    }
}

fn select(sel: &mut Vec<PathBuf>, all: &[PathBuf], p: &Path, command: bool, shift: bool) {
    if command {
        if let Some(i) = sel.iter().position(|x| x == p) {
            sel.remove(i);
        } else {
            sel.push(p.to_path_buf());
        }
    } else if shift
        && let Some(last) = sel.last()
        && let (Some(a), Some(b)) = (all.iter().position(|x| x == last), all.iter().position(|x| x == p))
    {
        *sel = all[a.min(b)..=a.max(b)].to_vec();
    } else {
        *sel = vec![p.to_path_buf()];
    }
}

const COL: Color32 = rgb(0x16191e);
const HEAD: Color32 = rgb(0x2b2f36);

fn row(p: &mut Pane, r: Rect, text: &str, lit: bool, dir: bool, salt: impl std::hash::Hash + std::fmt::Debug) -> egui::Response {
    let resp = p.ui.interact(r, egui::Id::unique(("alch-imp-row", p.t, salt)), Sense::click_and_drag());
    let pt = p.ui.painter();
    if lit {
        pt.rect_filled(r, 0.0, BLUE);
    } else if resp.hovered() {
        pt.rect_filled(r, 0.0, rgb(0x262a31));
    }
    let icon = if dir { crate::glyphs::ph::FOLDER } else { crate::glyphs::ph::WAVEFORM };
    crate::glyphs::paint(pt, Rect::from_min_size(r.min + vec2(4.0, 1.0), vec2(14.0, r.height() - 2.0)), icon, 10.0, if lit { Color32::WHITE } else { p.skin.dim });
    pt.with_clip_rect(r).text(pos2(r.min.x + 22.0, r.center().y), Align2::LEFT_CENTER, text, look::regular(10.5), Color32::WHITE);
    resp
}

fn name_of(p: &Path) -> String {
    p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| p.to_string_lossy().into_owned())
}

/// The browser (below the Name bar, 0..w × y0..y0+h). The mode and Formant / Mapping choices are
/// `mode` (with LAST).
pub fn browser(p: &mut Pane, ui: &mut ImpUi, y0: f32, w: f32, h: f32) {
    let pt = p.ui.painter().clone();
    let full = p.rect(0.0, y0, w, h);
    pt.rect_filled(full, 0.0, rgb(0x1c2027));
    p.ui.interact(full, egui::Id::unique(("alch-imp-bg", p.t)), Sense::click());
    let m = p.ui.input(|i| i.modifiers);
    let dir = ui.dir.clone().unwrap_or_else(home);
    // the path navigator: each folder name goes there
    let mut x = 12.0;
    let comps: Vec<PathBuf> = dir.ancestors().map(|a| a.to_path_buf()).collect::<Vec<_>>().into_iter().rev().collect();
    for (k, c) in comps.iter().enumerate() {
        let n = if k == 0 { "/".to_string() } else { name_of(c) };
        let tw = n.chars().count() as f32 * 6.5 + 10.0;
        let r = p.rect(x, y0 + 8.0, tw, 20.0);
        let resp = p.ui.interact(r, egui::Id::unique(("alch-imp-path", p.t, k)), Sense::click());
        pt.text(r.center(), Align2::CENTER_CENTER, &n, look::regular(10.5), if resp.hovered() { Color32::WHITE } else { p.skin.text });
        if resp.clicked() {
            ui.dir = Some(c.clone());
            ui.sel.clear();
        }
        x += tw;
        if k + 1 < comps.len() {
            pt.text(pos2(p.rect(x, 0.0, 0.0, 0.0).min.x, r.center().y), Align2::LEFT_CENTER, "›", look::regular(10.5), p.skin.dim);
            x += 8.0;
        }
        if x > w * 0.5 {
            break;
        }
    }
    // star, parent folder, search, clear, magnifier, close
    let bx = w - 420.0;
    let star = p.rect(bx, y0 + 8.0, 22.0, 20.0);
    let sresp = p.ui.interact(star, egui::Id::unique(("alch-imp-star", p.t)), Sense::click());
    crate::glyphs::paint(&pt, star, crate::glyphs::ph::STAR, 13.0, if sresp.hovered() { Color32::WHITE } else { p.skin.dim });
    if sresp.clicked() {
        add_favorites(if ui.sel.is_empty() { std::slice::from_ref(&dir) } else { &ui.sel });
    }
    let up = p.rect(bx + 26.0, y0 + 8.0, 22.0, 20.0);
    let uresp = p.ui.interact(up, egui::Id::unique(("alch-imp-up", p.t)), Sense::click());
    crate::glyphs::paint(&pt, up, crate::glyphs::ph::ARROW_UP, 13.0, if uresp.hovered() { Color32::WHITE } else { p.skin.dim });
    if uresp.clicked()
        && let Some(par) = dir.parent()
    {
        ui.dir = Some(par.to_path_buf());
        ui.sel.clear();
    }
    let sr = p.rect(bx + 56.0, y0 + 8.0, 220.0, 20.0);
    let te = crate::alchpresets::put_at(p.ui, sr, egui::TextEdit::singleline(&mut ui.typed).hint_text("Search"));
    let enter = te.lost_focus() && p.ui.input(|i| i.key_pressed(egui::Key::Enter));
    let clr = p.rect(bx + 280.0, y0 + 8.0, 20.0, 20.0);
    let cresp = p.ui.interact(clr, egui::Id::unique(("alch-imp-clear", p.t)), Sense::click());
    crate::glyphs::paint(&pt, clr, crate::glyphs::ph::X_CIRCLE, 13.0, if cresp.hovered() { Color32::WHITE } else { p.skin.dim });
    let mag = p.rect(bx + 302.0, y0 + 8.0, 20.0, 20.0);
    let mresp = p.ui.interact(mag, egui::Id::unique(("alch-imp-mag", p.t)), Sense::click());
    crate::glyphs::paint(&pt, mag, crate::glyphs::ph::MAGNIFYING_GLASS, 13.0, if mresp.hovered() { Color32::WHITE } else { p.skin.dim });
    if cresp.clicked() {
        ui.typed.clear();
    }
    if enter || cresp.clicked() || mresp.clicked() {
        ui.search = ui.typed.trim().to_string();
    }
    let xr = p.rect(w - 32.0, y0 + 8.0, 20.0, 20.0);
    let xresp = p.ui.interact(xr, egui::Id::unique(("alch-imp-x", p.t)), Sense::click());
    crate::glyphs::paint(&pt, xr, crate::glyphs::ph::X, 15.0, if xresp.hovered() { Color32::WHITE } else { p.skin.text });
    if xresp.clicked() {
        ui.open = false;
        return;
    }
    // the columns
    let top = y0 + 36.0;
    let ch = h - 36.0 - 44.0;
    let lw = 190.0;
    let dw = 300.0;
    let fw = w - 24.0 - lw - dw - 8.0;
    // Locations
    let lr = p.rect(12.0, top, lw, ch);
    pt.rect_filled(lr, 0.0, COL);
    let mut y = top;
    let sections: [(&str, Vec<(String, PathBuf)>); 3] = [("Places", places()), ("Drives", drives()), ("Favorites", favorites().into_iter().map(|f| (name_of(&f), f)).collect())];
    for (title, items) in sections {
        pt.rect_filled(p.rect(12.0, y, lw, 17.0), 0.0, HEAD);
        p.text(18.0, y + 8.5, Align2::LEFT_CENTER, title, 10.0, p.skin.dim);
        y += 17.0;
        for (n, path) in items {
            if y + 17.0 > top + ch {
                break;
            }
            let r = p.rect(12.0, y, lw, 17.0);
            let resp = row(p, r, &n, ui.dir.as_deref() == Some(path.as_path()), true, ("loc", path.to_string_lossy().into_owned()));
            if resp.clicked() {
                if path.is_dir() {
                    ui.dir = Some(path.clone());
                } else if let Some(par) = path.parent() {
                    ui.dir = Some(par.to_path_buf());
                    ui.sel = vec![path.clone()];
                }
                if title == "Places" {
                    let _ = std::fs::create_dir_all(&path);
                }
            }
            y += 17.0;
        }
    }
    // the folder's contents
    let fx = 12.0 + lw + 4.0;
    let frr = p.rect(fx, top, fw, ch);
    pt.rect_filled(frr, 0.0, COL);
    let files = listing(&dir, &ui.search);
    let rows = ((ch / 17.0) as usize).max(1);
    let off_id = egui::Id::unique(("alch-imp-off", p.t));
    let mut off: usize = p.ui.data(|d| d.get_temp(off_id)).unwrap_or(0);
    if p.ui.rect_contains_pointer(frr) {
        let sc = p.ui.input(|i| i.smooth_scroll_delta.y);
        if sc.abs() > 0.5 {
            off = (off as i32 - (sc / 17.0).round() as i32).max(0) as usize;
        }
    }
    off = off.min(files.len().saturating_sub(rows));
    p.ui.data_mut(|d| d.insert_temp(off_id, off));
    let audio: Vec<PathBuf> = files.iter().filter(|f| !f.is_dir()).cloned().collect();
    for (i, f) in files.iter().enumerate().skip(off).take(rows) {
        let r = p.rect(fx, top + (i - off) as f32 * 17.0, fw, 17.0);
        let isdir = f.is_dir();
        let resp = row(p, r, &name_of(f), ui.sel.contains(f), isdir, ("file", f.to_string_lossy().into_owned()));
        if resp.double_clicked() {
            if isdir {
                ui.dir = Some(f.clone());
                ui.sel.clear();
            } else if !ui.drop.iter().any(|d| &d.0 == f) {
                // double-click: into the Dropzone
                let g = ui.drop.first().map(|d| d.1).unwrap_or(0);
                ui.drop.push((f.clone(), g));
            }
        } else if resp.clicked() {
            if isdir {
                ui.sel = vec![f.clone()];
            } else {
                select(&mut ui.sel, &audio, f, m.command, m.shift);
                if ui.preview {
                    p.actions.push(format!("imp-preview:{}", f.display()));
                }
            }
        }
    }
    if files.is_empty() {
        pt.text(frr.center(), Align2::CENTER_CENTER, "No folders or audio files", look::regular(11.0), p.skin.dim);
    }
    // the Dropzone
    let dx = fx + fw + 4.0;
    let dr = p.rect(dx, top, dw, ch);
    pt.rect_filled(dr, 0.0, COL);
    pt.rect_filled(p.rect(dx, top, dw, 17.0), 0.0, HEAD);
    p.text(dx + 6.0, top + 8.5, Align2::LEFT_CENTER, "Dropzone", 10.0, p.skin.dim);
    if ui.drop.is_empty() {
        pt.text(dr.center(), Align2::CENTER_CENTER, "Double-click files to gather them here", look::regular(10.5), p.skin.dim);
    }
    let multi = rr_groups(&ui.drop).len() > 1;
    let mut del = None;
    let mut new_rr = false;
    for i in 0..ui.drop.len() {
        let (f, g) = ui.drop[i].clone();
        let r = p.rect(dx, top + 17.0 + i as f32 * 17.0, dw, 17.0);
        let label = if multi { format!("RR {}  {}", g + 1, name_of(&f)) } else { name_of(&f) };
        let resp = row(p, r, &label, ui.drop_sel.contains(&i), false, ("drop", i));
        if resp.clicked() {
            if m.command {
                if let Some(k) = ui.drop_sel.iter().position(|x| *x == i) {
                    ui.drop_sel.remove(k);
                } else {
                    ui.drop_sel.push(i);
                }
            } else {
                ui.drop_sel = vec![i];
            }
        }
        if resp.secondary_clicked() && !ui.drop_sel.contains(&i) {
            ui.drop_sel = vec![i];
        }
        resp.context_menu_fit(|mu| {
            if mu.button("Delete").clicked() {
                del = Some(ui.drop_sel.clone());
            }
            if mu.button("Move to New RR Group").clicked() {
                new_rr = true;
            }
        });
        // drag to reorder
        if resp.drag_started() {
            ui.drag = Some(i);
        }
        if resp.dragged()
            && let (Some(from), Some(pp)) = (ui.drag, resp.interact_pointer_pos())
        {
            let to = (((pp.y - p.rect(0.0, top + 17.0, 0.0, 0.0).min.y) / 17.0).floor().max(0.0) as usize).min(ui.drop.len() - 1);
            if to != from {
                let it = ui.drop.remove(from);
                ui.drop.insert(to, it);
                ui.drag = Some(to);
                ui.drop_sel = vec![to];
            }
        }
        if resp.drag_stopped() {
            ui.drag = None;
        }
    }
    if new_rr {
        move_to_new_rr(&mut ui.drop, &ui.drop_sel);
    }
    if let Some(mut d) = del {
        d.sort_unstable();
        for i in d.into_iter().rev() {
            if i < ui.drop.len() {
                ui.drop.remove(i);
            }
        }
        ui.drop_sel.clear();
    }
    pt.line_segment([pos2(dr.min.x, dr.max.y), pos2(dr.max.x, dr.max.y)], Stroke::new(1.0, HEAD));
    // the analysis modes, Mapping, Preview, Cancel, Import
    let by = top + ch + 12.0;
    let (mut mode, mut formant, mut drum) = last_mode();
    let zones = ui.purpose != Purpose::Source;
    p.text(12.0, by + 10.0, Align2::LEFT_CENTER, "Analysis Mode", 10.0, p.skin.dim);
    let labels = ["Additive", "Spectral", "Add+Spec", "Formant", "Granular", "Sampler"];
    for (k, n) in labels.iter().enumerate() {
        let r = p.rect(96.0 + k as f32 * 74.0, by, 72.0, 20.0);
        let (lit, enabled) = match k {
            3 => (formant && mode <= M_ADDSPEC, mode <= M_ADDSPEC && !zones),
            _ => {
                let mi = if k > 3 { k - 1 } else { k };
                (mode == mi, !zones || mi == M_SAMP)
            }
        };
        if rack::flat(p, r, n, lit || (zones && k == 5), enabled, ("imp-mode", k)) {
            if k == 3 {
                formant = !formant;
            } else {
                mode = if k > 3 { k - 1 } else { k };
            }
        }
    }
    p.text(552.0, by + 10.0, Align2::LEFT_CENTER, "Mapping", 10.0, p.skin.dim);
    let mresp = rack::field_btn(p, p.rect(600.0, by, 70.0, 20.0), if drum { "Drum" } else { "Pitch" }, "imp-map", true);
    egui::Popup::menu(&mresp).show_fit(|mu| {
        if mu.selectable_label(!drum, "Pitch").clicked() {
            drum = false;
        }
        if mu.selectable_label(drum, "Drum").clicked() {
            drum = true;
        }
    });
    set_mode(mode, formant, drum);
    // Max Size: for EXS instruments, how many of their samples come in
    let has_exs = ui.drop.iter().any(|d| is_exs(&d.0)) || ui.sel.iter().any(|f| is_exs(f));
    p.text(690.0, by + 10.0, Align2::LEFT_CENTER, "Max Size", 10.0, p.skin.dim);
    let msz = rack::field_btn(p, p.rect(746.0, by, 110.0, 20.0), ui.max_size.name(), "imp-maxsize", has_exs);
    egui::Popup::menu(&msz).show_fit(|mu| {
        for m in lg_synth::alchemy_maxsize::MaxSize::ALL {
            if mu.selectable_label(ui.max_size == m, m.name()).clicked() {
                ui.max_size = m;
            }
        }
    });
    if rack::flat(p, p.rect(w - 260.0, by, 70.0, 20.0), "Preview", ui.preview, true, "imp-preview") {
        ui.preview = !ui.preview;
    }
    if rack::flat(p, p.rect(w - 172.0, by, 72.0, 20.0), "Cancel", false, true, "imp-cancel") {
        ui.open = false;
        return;
    }
    let mut files: Vec<Vec<PathBuf>> = if !ui.drop.is_empty() { rr_groups(&ui.drop) } else { vec![ui.sel.iter().filter(|f| is_audio(f) || is_exs(f)).cloned().collect()] };
    // several files into one source: WAVE and AIFF only
    multi_wave_aiff(&mut files);
    let can = files.iter().any(|g| !g.is_empty());
    if rack::flat(p, p.rect(w - 92.0, by, 80.0, 20.0), "Import", can, can, "imp-go") {
        ui.pending = Some(Request { src: ui.src, purpose: ui.purpose, groups: files, mode: if zones || has_exs { M_SAMP } else { mode }, formant, drum, max_size: ui.max_size });
        ui.open = false;
    }
}

/// A multifile import into one source takes only WAVE and AIFF files.
pub fn multi_wave_aiff(files: &mut [Vec<PathBuf>]) {
    if files.iter().map(|g| g.len()).sum::<usize>() > 1 {
        for g in files.iter_mut() {
            g.retain(|f| f.extension().is_some_and(|e| matches!(e.to_string_lossy().to_lowercase().as_str(), "wav" | "wave" | "aif" | "aiff" | "exs")));
        }
    }
}

/// Imports the request's files into the source: Sampler zones (round-robin groups from the
/// Dropzone; Pitch or Drum mapping), the granular sample, or additive / spectral resynthesis
/// (Add+Spec: both, the spectral part as noise with its low cut high) with the source set to the
/// mode's defaults (Num Partials from the analysis, effect unit 1 Harmonic, loop Continuous
/// between the analysis' loop markers, Speed 100 %). One undo step.
pub fn run(app: &mut crate::app::App, t: usize, req: Request, doc: &mut lg_synth::alchemy_zones::ZoneDoc) {
    use lg_synth::alchemy_partials as ap;
    use lg_synth::alchemy_zones as az;
    let s = req.src.min(3);
    let s32 = s as u32;
    let first = req.groups.iter().flatten().next().cloned();
    let Some(first) = first else { return };
    crate::instwin::checkpoint(app, t, "Import Audio");
    let mapping = if req.drum { az::Mapping::Drum } else { az::Mapping::Pitch };
    let mut set: Vec<(u32, f32)> = vec![(277 + s32, 1.0)];
    match req.purpose {
        Purpose::Group | Purpose::Source if req.mode == M_SAMP => {
            let sets = sample_sets(app, &req);
            let rr = sets.len() > 1;
            for files in sets {
                doc.src[s].import(files, mapping, rr);
            }
            doc.src[s].path = Some(first.clone());
            set.extend([(az::SAMP_ON + s32, 1.0), (313 + s32, 0.0)]);
        }
        Purpose::AddZone(g) => {
            let files: Vec<_> = sample_sets(app, &req).into_iter().flatten().collect();
            let zones = az::map_zones(files, mapping);
            let g = Some(g).filter(|&g| g < doc.src[s].groups.len());
            doc.src[s].paste(zones, g);
        }
        Purpose::Exchange(g, z) => {
            let Some(f) = crate::alchemywin::zone_files(&[first], app).pop() else { return };
            if let Some(zn) = doc.src[s].zone_mut(g, z) {
                let n = f.audio.frames() as u32;
                zn.name = f.name;
                zn.file = f.path;
                zn.audio = Some(f.audio);
                if let Some(r) = f.root {
                    zn.key = r;
                }
                zn.start = 0;
                zn.end = n;
                zn.set_loop(0, n);
                zn.xfade = zn.xfade.min(n);
            }
        }
        _ => {
            let a = match lg_synth::wav::read_audio(&first) {
                Ok(a) => a,
                Err(e) => return app.tell(format!("Couldn't import {}: {e}", first.display())),
            };
            // imported audio is analysed for tempo (Sample Tempo: Off when it has none)
            let tempo = lg_synth::quick::detect_tempo(&a).map(|b| b.clamp(5.0, 990.0)).unwrap_or(0.0);
            set.push((lg_synth::alchemy::SAMPLE_TEMPO + s32, tempo));
            if req.mode == M_GRAN {
                if let Some(id) = crate::instwin::track_id(app, t) {
                    app.inst.alch_audio.insert(id, (first.clone(), std::sync::Arc::new(a)));
                }
                doc.src[s].path = Some(first.clone());
                set.extend([(313 + s32, 1.0), (az::SAMP_ON + s32, 0.0), (297 + s32, 0.0), (293 + s32, 0.0), (309 + s32, 0.0)]);
            } else {
                // the analysis runs in the background behind a progress dialog with Cancel
                let (mode, formant) = (req.mode, req.formant);
                let name = first.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                let (tx, rx) = std::sync::mpsc::channel();
                std::thread::spawn(move || {
                    let _ = tx.send(analyse(&a, mode, formant));
                });
                if let Ok(mut j) = JOB.lock() {
                    *j = Some(Job { name, track: crate::instwin::track_id(app, t), src: s, mode, rx, set, path: first.clone() });
                }
                return;
            }
        }
    }
    crate::instwin::set_params(app, t, &set);
    crate::alchemywin::store_zones(app, t, doc.clone());
    crate::instwin::bump(app, t);
}

/// The sample files a request imports, per group: audio files read as they are, EXS instruments
/// as their zones' samples under the request's Max Size.
fn sample_sets(app: &mut crate::app::App, req: &Request) -> Vec<Vec<lg_synth::alchemy_zones::ImportFile>> {
    let mut sets = Vec::new();
    for g in &req.groups {
        let (exs, audio): (Vec<&PathBuf>, Vec<&PathBuf>) = g.iter().partition(|f| is_exs(f));
        let files = crate::alchemywin::zone_files(&audio.into_iter().cloned().collect::<Vec<_>>(), app);
        if !files.is_empty() {
            sets.push(files);
        }
        for e in exs {
            let layers = exs_import_files(e, req.max_size);
            if layers.is_empty() {
                app.tell(format!("Couldn't import {}: no samples found", e.display()));
            }
            sets.extend(layers);
        }
    }
    sets
}

/// A finished analysis: the source's additive data, spectral data (Spectral / Add+Spec) and
/// formant shape (Formant on).
pub struct Analysed {
    pub add: lg_synth::alchemy_add::AddData,
    pub spec: Option<lg_synth::alchemy_spec::SpecData>,
    pub formant: Option<lg_synth::alchemy_formant::FormantData>,
}

/// Additive analysis, plus spectral for Spectral / Add+Spec, plus the formant shape (the data
/// flattened by it) when Formant is on.
pub fn analyse(a: &lg_synth::wav::Audio, mode: usize, formant: bool) -> Analysed {
    use lg_synth::alchemy_formant::FormantData;
    let mut d = analyze(a);
    let add = mode != M_SPEC;
    let mut sd = (mode != M_ADD).then(|| analyze_spec(a, d.root));
    let f = if formant {
        let f = if add { FormantData::from_add(&mut d) } else { FormantData::from_spec(sd.as_mut().expect("spectral data")) };
        if add && let Some(x) = sd.as_mut() {
            FormantData::from_spec(x);
        }
        Some(f)
    } else {
        None
    };
    Analysed { add: d, spec: sd, formant: f }
}

/// An analysis import in progress.
struct Job {
    name: String,
    track: Option<u64>,
    src: usize,
    mode: usize,
    rx: std::sync::mpsc::Receiver<Analysed>,
    set: Vec<(u32, f32)>,
    path: PathBuf,
}

static JOB: Mutex<Option<Job>> = Mutex::new(None);

/// Each frame of the Alchemy window: the import progress dialog (Cancel drops the import), or
/// the finished analysis applied to its source (the source set to the mode's defaults: Num
/// Partials from the analysis, effect unit 1 Harmonic, loop Continuous between the analysis'
/// loop markers, Speed 100 %; Add+Spec's spectral part as noise above a high low cut).
pub fn poll(app: &mut crate::app::App, ctx: &egui::Context, t: usize) {
    use lg_synth::alchemy_partials as ap;
    use lg_synth::alchemy_zones as az;
    let Ok(mut g) = JOB.lock() else { return };
    let Some(job) = g.as_ref() else { return };
    if job.track != crate::instwin::track_id(app, t) {
        return;
    }
    match job.rx.try_recv() {
        Ok(r) => {
            let job = g.take().expect("job");
            drop(g);
            let (s, s32) = (job.src, job.src as u32);
            let Some(id) = job.track else { return };
            let mut doc = app.inst.alch_zones.get(&id).cloned().unwrap_or_default();
            let d = r.add;
            let dur = d.duration().max(1e-3);
            let (ls, le) = (d.markers.get(2).copied().unwrap_or(0.0) / dur, d.markers.get(3).copied().unwrap_or(dur) / dur);
            let (add, spec) = (job.mode != M_SPEC, job.mode != M_ADD);
            let mut set = job.set;
            set.extend([
                (293 + s32, if add { 1.0 } else { 0.0 }),
                (309 + s32, if spec { 1.0 } else { 0.0 }),
                (297 + s32, 0.0),
                (313 + s32, 0.0),
                (az::SAMP_ON + s32, 0.0),
                (ap::id(s, ap::A_NUM), d.suggested_partials() as f32),
                (ap::id(s, ap::U1), 1.0),
                (ap::id(s, ap::U1 + 1), 1.0),
                (ap::id(s, ap::SP_MODE), if job.mode == M_ADDSPEC { 1.0 } else { 0.0 }),
                (ap::id(s, ap::SP_LO), if job.mode == M_ADDSPEC { 0.7 } else { 0.0 }),
                (az::LOOP_MODE + s32, 1.0),
                (az::LOOP_START + s32, ls),
                (az::LOOP_END + s32, le),
                (39 + s32, 0.2),
                (ap::id(s, lg_synth::alchemy_formant::FA_ON), if r.formant.is_some() { 1.0 } else { 0.0 }),
            ]);
            doc.src[s].formant = r.formant.map(std::sync::Arc::new);
            doc.src[s].spec = r.spec.map(std::sync::Arc::new);
            doc.src[s].add = Some(std::sync::Arc::new(d));
            doc.src[s].path = Some(job.path);
            crate::instwin::set_params(app, t, &set);
            crate::alchemywin::store_zones(app, t, doc);
            crate::instwin::bump(app, t);
        }
        Err(std::sync::mpsc::TryRecvError::Disconnected) => *g = None,
        Err(std::sync::mpsc::TryRecvError::Empty) => {
            let name = job.name.clone();
            let mut cancel = false;
            egui::Modal::new(egui::Id::new("alch-import-progress")).show(ctx, |ui| {
                ui.set_width(300.0);
                ui.label(format!("Importing \u{201c}{name}\u{201d}…"));
                ui.add(egui::ProgressBar::new(((ctx.input(|i| i.time) * 0.7) % 1.0) as f32).animate(true));
                ui.horizontal(|ui| {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.button("Cancel").clicked() {
                            cancel = true;
                        }
                    });
                });
            });
            ctx.request_repaint();
            if cancel {
                *g = None;
            }
        }
    }
}

/// Spectral analysis of a file (stereo kept), played back at its own pitch by `root`.
pub fn analyze_spec(a: &lg_synth::wav::Audio, root: u8) -> lg_synth::alchemy_spec::SpecData {
    let right = a.channels.get(1).map(|c| c.as_slice());
    lg_synth::alchemy_spec::SpecData::analyze(a.channels.first().map(|c| c.as_slice()).unwrap_or(&[]), right, a.rate as f32, root)
}

/// Additive analysis of a file: its pitch (the root key plays it at its own pitch; unpitched
/// sounds at C3), stereo pans kept.
pub fn analyze(a: &lg_synth::wav::Audio) -> lg_synth::alchemy_add::AddData {
    let ch = a.channels.len().max(1) as f32;
    let mono: Vec<f32> = (0..a.frames()).map(|i| a.channels.iter().map(|c| c.get(i).copied().unwrap_or(0.0)).sum::<f32>() / ch).collect();
    let data = lg_synth::sampler::SampleData { rate: a.rate as f32, ch: vec![lg_synth::sampler::Pcm::F32(mono.clone())] };
    let (root, f0) = lg_synth::sampler_doc::detect_pitch(&data).map(|(k, c)| (k, lg_dsp::midi_hz(k as f32 + c / 100.0))).unwrap_or((60, lg_dsp::midi_hz(60.0)));
    if a.channels.len() >= 2 {
        lg_synth::alchemy_add::AddData::analyze(&a.channels[0], Some(&a.channels[1]), a.rate as f32, f0, root, 600)
    } else {
        lg_synth::alchemy_add::AddData::analyze(&mono, None, a.rate as f32, f0, root, 600)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn auto_sampled_sfz_imports_as_velocity_layers() {
        let a = crate::autosampler::sfz_text(&[("S/a_60_64.wav".into(), 60, 0, 66, 1, 64, 1, 1, None), ("S/a_72_64.wav".into(), 72, 67, 127, 1, 64, 1, 1, None), ("S/a_60_127.wav".into(), 60, 0, 66, 65, 127, 1, 1, None)], false);
        let l = sfz_layers(&a);
        assert_eq!(l.len(), 2, "two velocity layers");
        assert_eq!(l[0], vec![("./S/a_60_64.wav".to_string(), 60), ("./S/a_72_64.wav".to_string(), 72)]);
        assert_eq!(l[1][0].1, 60);
        assert!(is_exs(Path::new("x.sfz")));
    }

    #[test]
    fn multifile_wave_aiff_only() {
        let mut g = vec![vec![PathBuf::from("a.wav"), PathBuf::from("b.caf"), PathBuf::from("c.AIF")]];
        multi_wave_aiff(&mut g);
        assert_eq!(g[0].len(), 2);
        let mut one = vec![vec![PathBuf::from("b.caf")]];
        multi_wave_aiff(&mut one);
        assert_eq!(one[0].len(), 1);
    }

    #[test]
    fn dropzone_groups() {
        let mut d: Vec<(PathBuf, usize)> = ["a.wav", "b.wav", "c.wav"].iter().map(|n| (PathBuf::from(n), 0)).collect();
        move_to_new_rr(&mut d, &[1, 2]);
        let g = rr_groups(&d);
        assert_eq!(g.len(), 2);
        assert_eq!(g[1], vec![PathBuf::from("b.wav"), PathBuf::from("c.wav")]);
    }

    #[test]
    fn listing_filters() {
        let dir = std::env::temp_dir().join(format!("alch-imp-{}", std::process::id()));
        let _ = std::fs::create_dir_all(dir.join("Sub"));
        for n in ["Kick.wav", "pad.AIF", "notes.txt", ".hidden.wav"] {
            let _ = std::fs::write(dir.join(n), b"x");
        }
        let l: Vec<String> = listing(&dir, "").iter().map(|p| name_of(p)).collect();
        assert_eq!(l, vec!["Sub", "Kick.wav", "pad.AIF"]);
        assert_eq!(listing(&dir, "kick").len(), 1);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn selection_ranges() {
        let all: Vec<PathBuf> = ["a", "b", "c", "d"].iter().map(PathBuf::from).collect();
        let mut s = vec![PathBuf::from("b")];
        select(&mut s, &all, Path::new("d"), false, true);
        assert_eq!(s.len(), 3);
        select(&mut s, &all, Path::new("c"), true, false);
        assert_eq!(s, vec![PathBuf::from("b"), PathBuf::from("d")]);
    }
}
