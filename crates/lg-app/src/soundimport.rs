//! File ▸ Import ▸ Apple Sound Library…: the user's own copy of Apple's sound content (a folder
//! or a mounted Mac disk) used where it is. Nothing is copied or changed, and Studio ships none
//! of it.
//!
//! The folder is scanned and its content sorted: Apple Loops (.caf / .aif with loop chunks:
//! audio loops, MIDI loops, one-shots), Sampler instruments (.exs, their samples looked up by
//! the Mac paths inside them), Alchemy and Ultrabeat sample folders, and the formats Studio
//! doesn't read yet (patches, channel strip settings, plug-in settings, Drum Kit Designer kits,
//! impulse responses), which are only counted. The loops become a Browser location, the
//! Sampler instruments Browser instruments (pack "Sampler Instruments"), the Alchemy sample
//! folders places in Alchemy's Import window; EXS instruments anywhere in Studio find their
//! samples in the library. The library is remembered across launches
//! (~/.config/bramble-studio/apple-library.txt); when it has moved, Locate… points Studio at
//! its new place. A result sheet shows the counts.
//!
//! Checks: LG_IMPORT_LIBRARY=<folder> stands in for the folder dialog; LG_IMPORT_SHOW=1 skips
//! the result sheet and shows the Browser's loops.

use crate::app::App;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock, RwLock};

pub const COMMANDS: &[&str] = &["Apple Sound Library…", "Import Apple Sound Library…", "Mac Sound Library…", "Import Mac Sound Library…"];
/// The Browser pack the library's Sampler instruments show in.
pub const EXS_PACK: &str = "Sampler Instruments";
/// The Browser location the library's loops show in.
pub const LOOPS_LOCATION: &str = "Apple Loops";

/// What a scan found.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Scan {
    pub root: PathBuf,
    pub files: usize,
    pub audio_loops: usize,
    pub midi_loops: usize,
    pub one_shots: usize,
    /// The folders that hold Apple Loops.
    pub loop_dirs: Vec<PathBuf>,
    /// Sampler (EXS) instruments, and their sample references found / not found.
    pub exs: Vec<PathBuf>,
    pub exs_samples: usize,
    pub exs_missing: usize,
    /// Audio in the Sampler instruments' sample folders.
    pub sampler_samples: usize,
    pub alchemy_samples: usize,
    pub alchemy_dirs: Vec<PathBuf>,
    pub ultrabeat_samples: usize,
    pub ultrabeat_dirs: Vec<PathBuf>,
    /// Not read yet: counted only.
    pub patches: usize,
    pub channel_strips: usize,
    pub plugin_settings: usize,
    pub drum_kits: usize,
    pub impulse_responses: usize,
    /// Audio files that are none of the above.
    pub other_audio: usize,
    /// The disks (folders holding a "Library") the instruments sit on: their Mac sample paths
    /// are looked up there too.
    pub mac_roots: Vec<PathBuf>,
}

impl Scan {
    pub fn loops(&self) -> usize {
        self.audio_loops + self.midi_loops + self.one_shots
    }

    /// The folder the Browser's loops location points at: the loop folders' common parent.
    pub fn loops_folder(&self) -> Option<PathBuf> {
        let first = self.loop_dirs.first()?;
        let mut common: Vec<_> = first.components().collect();
        for d in &self.loop_dirs[1..] {
            let c: Vec<_> = d.components().collect();
            let n = common.iter().zip(&c).take_while(|(a, b)| a == b).count();
            common.truncate(n);
        }
        Some(common.iter().collect())
    }

    /// The sheet's rows: (what, count, where it went).
    pub fn rows(&self) -> Vec<(String, usize, &'static str)> {
        let mut v = vec![
            ("Imported Loops (audio)".to_string(), self.audio_loops, "Browser ▸ Loops & One-Shots"),
            ("Imported Loops (MIDI)".to_string(), self.midi_loops, "Browser ▸ Loops & One-Shots (their audio)"),
            ("One-shots".to_string(), self.one_shots, "Browser ▸ Loops & One-Shots"),
            ("Sampler instruments".to_string(), self.exs.len(), "Browser ▸ Instruments"),
            ("Sampler samples".to_string(), self.sampler_samples, "used by the Sampler instruments"),
            ("Alchemist samples".to_string(), self.alchemy_samples, "Alchemist ▸ Import ▸ Places"),
            ("Ultrabeat samples".to_string(), self.ultrabeat_samples, "used by Ultrabeat imports"),
        ];
        v.retain(|r| r.1 > 0);
        v
    }

    /// The formats found but not read yet: (what, count).
    pub fn unsupported(&self) -> Vec<(&'static str, usize)> {
        let v = [("Patches", self.patches), ("Channel strip settings", self.channel_strips), ("Plug-in settings", self.plugin_settings), ("Drum Kit Designer kits", self.drum_kits), ("Impulse responses", self.impulse_responses)];
        v.into_iter().filter(|r| r.1 > 0).collect()
    }
}

fn ext(p: &Path) -> String {
    p.extension().map(|e| e.to_string_lossy().to_ascii_lowercase()).unwrap_or_default()
}

fn under(p: &Path, name: &str) -> bool {
    p.components().any(|c| c.as_os_str().to_string_lossy().eq_ignore_ascii_case(name))
}

fn push_dir(v: &mut Vec<PathBuf>, d: Option<&Path>) {
    if let Some(d) = d
        && !v.iter().any(|x| x == d)
    {
        v.push(d.to_path_buf());
    }
}

/// Scans `root` (symbolic links not followed, hidden files skipped). `progress` counts files.
pub fn scan(root: &Path, progress: Option<&std::sync::atomic::AtomicUsize>) -> Scan {
    let mut s = Scan { root: root.to_path_buf(), ..Default::default() };
    let mut stack = vec![(root.to_path_buf(), 0u32)];
    while let Some((dir, depth)) = stack.pop() {
        let Ok(rd) = std::fs::read_dir(&dir) else { continue };
        let mut ents: Vec<_> = rd.flatten().collect();
        ents.sort_by_key(|e| e.file_name());
        for e in ents {
            let p = e.path();
            if e.file_name().to_string_lossy().starts_with('.') {
                continue;
            }
            let Ok(ft) = e.file_type() else { continue };
            if ft.is_symlink() {
                continue;
            }
            if ft.is_dir() {
                match ext(&p).as_str() {
                    // (bundles: a patch is a folder)
                    "patch" => s.patches += 1,
                    "logicx" | "band" | "app" | "bundle" | "component" | "vst" | "vst3" => {}
                    _ if depth < 24 => stack.push((p, depth + 1)),
                    _ => {}
                }
                continue;
            }
            s.files += 1;
            if let Some(n) = progress {
                n.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            }
            classify(&mut s, &p);
        }
    }
    s.loop_dirs.sort();
    s.exs.sort();
    for x in &s.exs {
        push_dir(&mut s.mac_roots, mac_root(x).as_deref());
    }
    // the Sampler instruments' samples, as Studio will find them
    let mut roots = vec![root.to_path_buf()];
    roots.extend(s.mac_roots.iter().cloned());
    for x in &s.exs {
        let Some(inst) = std::fs::read(x).ok().and_then(|b| lg_synth::sampler::parse_exs(&b)) else { continue };
        for smp in &inst.samples {
            let fname = if smp.file.is_empty() { &smp.name } else { &smp.file };
            let mac = Path::new(&smp.path).join(fname);
            let near = x.parent().map(|d| d.join(fname)).is_some_and(|f| f.is_file());
            if mac.is_file() || near || lg_synth::sampler::reroot_in(&mac, &roots).is_some() {
                s.exs_samples += 1;
            } else {
                s.exs_missing += 1;
            }
        }
    }
    s
}

fn classify(s: &mut Scan, p: &Path) {
    let e = ext(p);
    match e.as_str() {
        "exs" => s.exs.push(p.to_path_buf()),
        "cst" => s.channel_strips += 1,
        "pst" | "aupreset" | "plist" if under(p, "Plug-In Settings") || e != "plist" => s.plugin_settings += 1,
        "sdir" => s.impulse_responses += 1,
        "caf" | "aif" | "aiff" | "aifc" | "wav" | "flac" | "m4a" | "mp3" => {
            if e != "wav"
                && let Some(i) = crate::aloops::info(p)
            {
                match (i.looped, i.midi.is_some()) {
                    (false, _) => s.one_shots += 1,
                    (true, true) => s.midi_loops += 1,
                    (true, false) => s.audio_loops += 1,
                }
                push_dir(&mut s.loop_dirs, p.parent());
            } else if under(p, "Alchemy Samples") {
                s.alchemy_samples += 1;
                push_dir(&mut s.alchemy_dirs, alchemy_top(p).as_deref());
            } else if under(p, "Ultrabeat Samples") {
                s.ultrabeat_samples += 1;
                push_dir(&mut s.ultrabeat_dirs, p.parent());
            } else if under(p, "Drum Kit Designer") {
                // (Drum Kit Designer's kits: samples and their kit files, not read yet)
                s.drum_kits += 1;
            } else if under(p, "Impulse Responses") || under(p, "Space Designer") {
                s.impulse_responses += 1;
            } else if under(p, "EXS Factory Samples") || under(p, "Sampler Files") || under(p, "Sampler Instruments") {
                s.sampler_samples += 1;
            } else {
                s.other_audio += 1;
            }
        }
        _ if under(p, "Drum Kit Designer") => s.drum_kits += 1,
        _ => {}
    }
}

/// The folder above the "Library" a file is in (the Mac disk it came from).
fn mac_root(p: &Path) -> Option<PathBuf> {
    let mut acc = PathBuf::new();
    for c in p.components() {
        if c.as_os_str() == "Library" {
            return Some(acc);
        }
        acc.push(c);
    }
    None
}

/// The "Alchemy Samples" folder a sample is in.
fn alchemy_top(p: &Path) -> Option<PathBuf> {
    let mut acc = PathBuf::new();
    for c in p.components() {
        acc.push(c);
        if c.as_os_str().to_string_lossy().eq_ignore_ascii_case("Alchemy Samples") {
            return Some(acc);
        }
    }
    None
}

// ---- the remembered library

/// The imported library: its root and what's in it (paths relative to the root, so Locate…
/// only has to change the root).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Library {
    pub root: PathBuf,
    pub loops: Option<PathBuf>,
    pub exs: Vec<PathBuf>,
    pub alchemy: Vec<PathBuf>,
    /// Further roots EXS sample paths are looked up in (relative; "" is the root itself).
    pub roots: Vec<PathBuf>,
    pub counts: Vec<(String, usize)>,
}

impl Library {
    pub fn from_scan(s: &Scan) -> Library {
        let rel = |p: &Path| p.strip_prefix(&s.root).map(Path::to_path_buf).unwrap_or_else(|_| p.to_path_buf());
        let mut counts: Vec<(String, usize)> = s.rows().into_iter().map(|r| (r.0, r.1)).collect();
        counts.extend(s.unsupported().into_iter().map(|(n, c)| (format!("{n} (not yet supported)"), c)));
        Library { root: s.root.clone(), loops: s.loops_folder().map(|p| rel(&p)), exs: s.exs.iter().map(|p| rel(p)).collect(), alchemy: s.alchemy_dirs.iter().map(|p| rel(p)).collect(), roots: s.mac_roots.iter().map(|p| rel(p)).filter(|p| !p.as_os_str().is_empty()).collect(), counts }
    }

    /// Every folder EXS sample paths are looked up in.
    pub fn all_roots(&self) -> Vec<PathBuf> {
        let mut v = vec![self.root.clone()];
        v.extend(self.roots.iter().map(|r| self.root.join(r)));
        v
    }

    pub fn present(&self) -> bool {
        self.root.is_dir()
    }

    pub fn loops_dir(&self) -> Option<PathBuf> {
        self.loops.as_ref().map(|l| self.root.join(l))
    }

    pub fn to_text(&self) -> String {
        let mut t = String::from("# Bramble Studio: the imported Apple sound library (files used where they are)\n");
        t += &format!("root\t{}\n", self.root.display());
        if let Some(l) = &self.loops {
            t += &format!("loops\t{}\n", l.display());
        }
        for x in &self.exs {
            t += &format!("exs\t{}\n", x.display());
        }
        for x in &self.alchemy {
            t += &format!("alchemy\t{}\n", x.display());
        }
        for x in &self.roots {
            t += &format!("disk\t{}\n", x.display());
        }
        for (n, c) in &self.counts {
            t += &format!("count\t{n}\t{c}\n");
        }
        t
    }

    pub fn from_text(t: &str) -> Option<Library> {
        let mut l = Library::default();
        for line in t.lines() {
            let f: Vec<&str> = line.split('\t').collect();
            match f.as_slice() {
                ["root", p] => l.root = PathBuf::from(p),
                ["loops", p] => l.loops = Some(PathBuf::from(p)),
                ["exs", p] => l.exs.push(PathBuf::from(p)),
                ["alchemy", p] => l.alchemy.push(PathBuf::from(p)),
                ["disk", p] => l.roots.push(PathBuf::from(p)),
                ["count", n, c] => l.counts.push((n.to_string(), c.parse().unwrap_or(0))),
                _ => {}
            }
        }
        (!l.root.as_os_str().is_empty()).then_some(l)
    }
}

fn file() -> Option<PathBuf> {
    // (checks don't touch the user's settings)
    if std::env::var_os("LG_SNAP").is_some() && std::env::var_os("LG_BROWSER_STATE").is_none() {
        return None;
    }
    let base = std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from).or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))?;
    Some(base.join("bramble-studio").join("apple-library.txt"))
}

fn slot() -> &'static RwLock<Option<Library>> {
    static S: OnceLock<RwLock<Option<Library>>> = OnceLock::new();
    S.get_or_init(|| {
        let l = file().and_then(|f| std::fs::read_to_string(f).ok()).and_then(|t| Library::from_text(&t));
        if let Some(l) = &l {
            lg_synth::sampler::set_library_roots(l.all_roots());
        }
        RwLock::new(l)
    })
}

/// The imported library (None: none imported).
pub fn library() -> Option<Library> {
    slot().read().ok()?.clone()
}

fn set_library(l: Option<Library>) {
    lg_synth::sampler::set_library_roots(l.iter().flat_map(|l| l.all_roots()).collect());
    if let (Some(f), Some(lib)) = (file(), &l) {
        if let Some(d) = f.parent() {
            let _ = std::fs::create_dir_all(d);
        }
        let _ = std::fs::write(f, lib.to_text());
    }
    if let Ok(mut s) = slot().write() {
        *s = l;
    }
}

/// Makes sure EXS instruments look inside the library (call before loading one).
pub fn ensure_roots() {
    let _ = slot();
}

/// Whether `dir` is the library's loops folder (scanned without the usual 5,000-file limit).
pub fn is_loops_dir(dir: &Path) -> bool {
    library().and_then(|l| l.loops_dir()).is_some_and(|d| d == dir)
}

/// Alchemy's Import window places: the library's Alchemy Samples folders.
pub fn alchemy_places() -> Vec<(String, PathBuf)> {
    let Some(l) = library() else { return Vec::new() };
    l.alchemy.iter().map(|a| (format!("Alchemy Samples ({})", l.root.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default()), l.root.join(a))).filter(|p| p.1.is_dir()).collect()
}

/// The library's Sampler instruments as Browser instruments (references to the .exs files).
pub fn browser_items() -> Vec<crate::soundlib::Item> {
    use crate::soundlib::{Item, Kind, LoopType, infer_tags};
    let Some(l) = library().filter(|l| l.present()) else { return Vec::new() };
    l.exs.iter().map(|rel| {
        let path = l.root.join(rel);
        let name = path.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
        let folders = rel.parent().map(|p| p.display().to_string()).unwrap_or_default();
        let mut tags = infer_tags(&format!("{folders} {name}"));
        tags.dedup();
        let category = tags.iter().find(|t| crate::soundlib::INSTRUMENTS.iter().any(|(m, _)| m == *t)).cloned().unwrap_or_else(|| "Sampler".into());
        Item { id: format!("exs:{}", path.display()), name, kind: Kind::Patch, loop_type: LoopType::Midi, category, path: Some(path), tags, groups: Vec::new(), pack: EXS_PACK.into(), user: false, bpm: None, key: None, minor: false, bars: None, seconds: None, location: None }
    }).collect()
}

/// A Sampler instrument from the library onto track `t` (Studio's Sampler plays the .exs).
pub fn load_exs(app: &mut App, t: usize, it: &crate::soundlib::Item) {
    let Some(p) = it.path.clone() else { return };
    ensure_roots();
    app.checkpoint("Change Patch");
    app.instrument_choice.insert(t, crate::soundlib::sampler_choice("Sampler", &[(0, p)]));
    if let Some(tr) = app.project.as_mut().and_then(|pr| pr.tracks.get_mut(t)) {
        tr.name = it.name.clone();
    }
    app.load_engine();
}

/// The Sampler for an .exs choice (soundlib::sampler_instrument).
pub fn exs_sampler(p: &Path, rate: f32) -> Option<Box<dyn lg_dsp::Instrument>> {
    ensure_roots();
    let dirs: Vec<PathBuf> = p.parent().map(|d| vec![d.to_path_buf()]).unwrap_or_default();
    lg_synth::sampler::Sampler::from_exs(p, &dirs, rate).ok().map(|s| Box::new(s) as Box<dyn lg_dsp::Instrument>)
}

// ---- the import

#[derive(Default)]
struct Job {
    root: PathBuf,
    files: Arc<std::sync::atomic::AtomicUsize>,
    result: Arc<Mutex<Option<Scan>>>,
}

#[derive(Default)]
struct Sheet {
    job: Option<Job>,
    shown: Option<Scan>,
    /// The library went missing: Locate… asked.
    locate: bool,
}

fn sheet_state() -> &'static Mutex<Sheet> {
    static S: OnceLock<Mutex<Sheet>> = OnceLock::new();
    S.get_or_init(Default::default)
}

pub fn command(app: &mut App, name: &str) -> bool {
    match name {
        "Apple Sound Library…" | "Import Apple Sound Library…" | "Mac Sound Library…" | "Import Mac Sound Library…" => {
            let dir = match std::env::var_os("LG_IMPORT_LIBRARY") {
                Some(d) => Some(PathBuf::from(d)),
                None if app.automated => None,
                None => kn_ui::files::FileDialog::new().set_title("Import Mac Sound Library").pick_folder(),
            };
            if let Some(d) = dir {
                start(app, d);
            }
            true
        }
        _ => false,
    }
}

/// Starts scanning `root` (a thread); the sheet shows the progress, then the result.
pub fn start(app: &App, root: PathBuf) {
    let job = Job { root: root.clone(), ..Default::default() };
    let (files, result, ctx) = (job.files.clone(), job.result.clone(), app.ctx.clone());
    std::thread::spawn(move || {
        let s = scan(&root, Some(&files));
        if let Ok(mut r) = result.lock() {
            *r = Some(s);
        }
        ctx.request_repaint();
    });
    if let Ok(mut st) = sheet_state().lock() {
        *st = Sheet { job: Some(job), ..Default::default() };
    }
}

/// A scan is running (snapshots wait for it).
pub fn scanning() -> bool {
    sheet_state().lock().is_ok_and(|s| s.job.is_some())
}

/// A finished scan registered: the library remembered, its loops a Browser location, the
/// Browser read again.
pub fn register(app: &mut App, s: &Scan) {
    let lib = Library::from_scan(s);
    let old = library();
    set_library(Some(lib.clone()));
    crate::browser::ensure_loaded_pub(app);
    // (the previous library's loops location goes; the new one comes in)
    let saved = &mut app.br.saved;
    if let Some(d) = old.and_then(|o| o.loops_dir()) {
        saved.locations.retain(|l| l.path != d);
    }
    if let Some(d) = lib.loops_dir()
        && !saved.locations.iter().any(|l| l.path == d)
    {
        saved.locations.push(crate::soundlib::Location { name: LOOPS_LOCATION.into(), path: d });
    }
    saved.save();
    crate::browser::reload(app);
}

/// Locate…: the library at its new place (same content, another root).
pub fn relocate(app: &mut App, new_root: PathBuf) {
    let Some(mut lib) = library() else { return };
    let old = lib.loops_dir();
    lib.root = new_root;
    let new = lib.loops_dir();
    set_library(Some(lib));
    crate::browser::ensure_loaded_pub(app);
    for l in app.br.saved.locations.iter_mut() {
        if Some(&l.path) == old.as_ref()
            && let Some(n) = &new
        {
            l.path = n.clone();
        }
    }
    app.br.saved.save();
    crate::browser::reload(app);
    app.tell("The sound library was located");
}

fn locate_dialog(app: &mut App) {
    if app.automated {
        return;
    }
    if let Some(d) = kn_ui::files::FileDialog::new().set_title("Locate the Mac Sound Library").pick_folder() {
        relocate(app, d);
    }
}

/// The Browser location's shortcut menu: Locate… for the library's loops (shown when it moved).
pub fn location_menu(app: &mut App, ui: &mut egui::Ui, path: &Path) {
    let Some(lib) = library() else { return };
    if lib.loops_dir().as_deref() != Some(path) {
        return;
    }
    let missing = !lib.present();
    if ui.add(egui::Button::new(if missing { "Locate… (the library has moved)" } else { "Locate…" })).on_hover_text("Point Studio at the sound library's new place").clicked() {
        locate_dialog(app);
        ui.close();
    }
}

/// Each frame: the import sheet (progress, then the counts), and the "library has moved"
/// question once a session.
pub fn sheet(app: &mut App, ctx: &egui::Context) {
    // a remembered library that's gone: ask once
    static ASKED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    if !app.automated && !ASKED.swap(true, std::sync::atomic::Ordering::Relaxed) && library().is_some_and(|l| !l.present()) {
        if let Ok(mut st) = sheet_state().lock() {
            st.locate = true;
        }
    }
    let Ok(mut st) = sheet_state().lock() else { return };
    if let Some(job) = &st.job {
        let done = job.result.lock().ok().and_then(|mut r| r.take());
        match done {
            Some(s) => {
                st.job = None;
                drop(st);
                register(app, &s);
                st = match sheet_state().lock() {
                    Ok(g) => g,
                    Err(_) => return,
                };
                st.shown = Some(s);
                // (checks: LG_IMPORT_SHOW=1 goes straight to the Browser)
                if std::env::var_os("LG_IMPORT_SHOW").is_some() {
                    st.shown = None;
                    drop(st);
                    app.show_browser = true;
                    crate::browser::run(app, "Show Loops & One-Shots in Browser", true);
                    return;
                }
            }
            None => {
                let (n, root) = (job.files.load(std::sync::atomic::Ordering::Relaxed), job.root.clone());
                ctx.request_repaint_after(std::time::Duration::from_millis(100));
                egui::Modal::new(egui::Id::new("apple-library-scan")).show(ctx, |ui| {
                    ui.set_width(420.0);
                    ui.label(egui::RichText::new("Importing Mac Sound Library").strong());
                    ui.add_space(6.0);
                    ui.label(format!("Scanning “{}”…", root.display()));
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label(crate::counts::count(n, "file", "files"));
                    });
                });
                return;
            }
        }
    }
    if st.locate {
        let mut close = false;
        let mut locate = false;
        let root = library().map(|l| l.root.display().to_string()).unwrap_or_default();
        egui::Modal::new(egui::Id::new("apple-library-moved")).show(ctx, |ui| {
            ui.set_width(420.0);
            ui.label(egui::RichText::new("The Mac Sound Library can’t be found").strong());
            ui.add_space(6.0);
            ui.label(format!("It was at “{root}”. Its loops and instruments stay in the Browser once Studio knows where it is now."));
            ui.add_space(10.0);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.button("Locate…").clicked() {
                    locate = true;
                }
                if ui.button("Not Now").clicked() {
                    close = true;
                }
            });
        });
        if close || locate {
            st.locate = false;
        }
        if locate {
            drop(st);
            locate_dialog(app);
        }
        return;
    }
    let Some(s) = st.shown.clone() else { return };
    drop(st);
    let mut close = false;
    let mut browse = false;
    egui::Modal::new(egui::Id::new("apple-library-result")).show(ctx, |ui| {
        result_ui(ui, &s, &mut close, &mut browse);
    });
    if close || browse {
        if let Ok(mut st) = sheet_state().lock() {
            st.shown = None;
        }
    }
    if browse {
        app.show_browser = true;
        crate::browser::run(app, "Show Loops & One-Shots in Browser", true);
    }
}

/// The result sheet's content.
fn result_ui(ui: &mut egui::Ui, s: &Scan, close: &mut bool, browse: &mut bool) {
    use crate::look;
    ui.set_width(460.0);
    ui.label(egui::RichText::new("Mac Sound Library Imported").strong().size(13.0));
    ui.add_space(2.0);
    ui.label(egui::RichText::new(s.root.display().to_string()).size(11.0).color(look::text_dim()));
    ui.add_space(8.0);
    let total = s.loops() + s.exs.len() + s.sampler_samples + s.alchemy_samples + s.ultrabeat_samples;
    if total == 0 {
        ui.label("No loops, Sampler instruments or sample folders were found in this folder.");
    }
    egui::Grid::new("apple-lib-counts").num_columns(3).spacing([14.0, 4.0]).show(ui, |ui| {
        for (what, n, to) in s.rows() {
            ui.label(what);
            ui.label(egui::RichText::new(n.to_string()).strong());
            ui.label(egui::RichText::new(to).size(11.0).color(look::text_dim()));
            ui.end_row();
        }
    });
    if s.exs_missing > 0 {
        ui.add_space(4.0);
        ui.label(egui::RichText::new(format!("{} of the Sampler instruments’ samples weren’t found in this folder.", s.exs_missing)).size(11.0).color(look::text_dim()));
    }
    let un = s.unsupported();
    if !un.is_empty() {
        ui.add_space(8.0);
        ui.label(egui::RichText::new("Not yet supported").strong());
        ui.add_space(2.0);
        egui::Grid::new("apple-lib-unsupported").num_columns(2).spacing([14.0, 4.0]).show(ui, |ui| {
            for (what, n) in un {
                ui.label(what);
                ui.label(n.to_string());
                ui.end_row();
            }
        });
    }
    ui.add_space(8.0);
    ui.label(egui::RichText::new("Nothing was copied or changed: Studio uses the files where they are and remembers this folder.").size(11.0).color(look::text_dim()));
    ui.add_space(10.0);
    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
        if ui.add(egui::Button::new("Done").fill(look::accent())).clicked() {
            *close = true;
        }
        if s.loops() > 0 && ui.button("Show in Browser").clicked() {
            *browse = true;
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use lg_audio::apple_loop as al;

    /// A small library: two Apple Loops (Studio-made CAF fixtures), a one-shot, an EXS-like
    /// file, Alchemy samples, a patch bundle, a channel strip setting and a plain WAV.
    fn fixture(dir: &Path) {
        let loops = dir.join("Library/Audio/Apple Loops/Apple/01 Test Pack");
        std::fs::create_dir_all(&loops).unwrap();
        let tone: Vec<f32> = (0..8 * 26_460 * 2).map(|i| ((i / 2) as f32 * 0.03).sin() * 0.3).collect();
        let marks = [0u64, 26_460, 52_920, 211_680];
        let w = |name: &str, pairs: &[(&str, &str)], m: &[u64]| std::fs::write(loops.join(name), lg_audio::caf::write_lpcm16(44_100, 2, &tone, &al::caf_chunks(pairs, m, 50, 16))).unwrap();
        w("Test Keys 01.caf", &[("beat count", "8"), ("key signature", "A"), ("key type", "minor"), ("time signature", "4/4"), ("category", "Keyboards"), ("subcategory", "Piano"), ("genre", "Jazz"), ("descriptors", "Single,Acoustic")], &marks);
        w("Test Beat 01.caf", &[("beat count", "8"), ("category", "Drums"), ("key type", "neither")], &marks);
        w("Test Hit.caf", &[("category", "Sound Effect")], &[]);
        let alc = dir.join("Library/Application Support/Logic/Alchemy Samples/Pads");
        std::fs::create_dir_all(&alc).unwrap();
        std::fs::write(alc.join("pad.wav"), lg_audio::AudioFile::new(44_100, 1, vec![0.0; 100]).wav_bytes()).unwrap();
        let p = dir.join("Library/Application Support/Logic/Patches/Instrument/Piano.patch");
        std::fs::create_dir_all(&p).unwrap();
        std::fs::write(p.join("data.plist"), b"x").unwrap();
        let cs = dir.join("Library/Application Support/Logic/Channel Strip Settings");
        std::fs::create_dir_all(&cs).unwrap();
        std::fs::write(cs.join("Warm.cst"), b"x").unwrap();
        std::fs::write(dir.join("notes.wav"), lg_audio::AudioFile::new(44_100, 1, vec![0.0; 100]).wav_bytes()).unwrap();
    }

    #[test]
    fn scan_sorts_the_library() {
        let dir = std::env::temp_dir().join(format!("lg-soundimport-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        fixture(&dir);
        let s = scan(&dir, None);
        assert_eq!((s.audio_loops, s.midi_loops, s.one_shots), (2, 0, 1));
        assert_eq!(s.loops_folder(), Some(dir.join("Library/Audio/Apple Loops/Apple/01 Test Pack")));
        assert_eq!((s.alchemy_samples, s.patches, s.channel_strips, s.other_audio), (1, 1, 1, 1));
        assert_eq!(s.alchemy_dirs, vec![dir.join("Library/Application Support/Logic/Alchemy Samples")]);
        assert_eq!(s.unsupported(), vec![("Patches", 1), ("Channel strip settings", 1)]);
        // the library remembered relative to its root: Locate… moves only the root
        let lib = Library::from_scan(&s);
        let back = Library::from_text(&lib.to_text()).unwrap();
        assert_eq!(back, lib);
        let mut moved = back.clone();
        moved.root = PathBuf::from("/elsewhere");
        assert_eq!(moved.loops_dir(), Some(PathBuf::from("/elsewhere/Library/Audio/Apple Loops/Apple/01 Test Pack")));
        // nothing in the library was changed
        let keys = dir.join("Library/Audio/Apple Loops/Apple/01 Test Pack/Test Keys 01.caf");
        let before = std::fs::read(&keys).unwrap();
        let it = crate::soundlib::analyze(&keys, "Apple Loops", Some(0), "").unwrap();
        assert_eq!(std::fs::read(&keys).unwrap(), before);
        // the Browser item carries the file's own tempo, key, bars and tags
        assert_eq!(it.kind, crate::soundlib::Kind::Loop);
        assert_eq!(it.bpm, Some(100.0));
        assert_eq!((it.key.as_deref(), it.minor, it.bars), (Some("A"), true, Some(2)));
        assert!(it.tags.iter().any(|t| t == "Piano") && it.tags.iter().any(|t| t == "Jazz"), "{:?}", it.tags);
        assert_eq!(it.pack, "Test Pack");
        assert!(!it.user, "Apple's loops can't be renamed or deleted from the Browser");
        let beat = crate::soundlib::analyze(&dir.join("Library/Audio/Apple Loops/Apple/01 Test Pack/Test Beat 01.caf"), "Apple Loops", Some(0), "").unwrap();
        assert_eq!(beat.key, None, "drum loops have no key");
        let hit = crate::soundlib::analyze(&dir.join("Library/Audio/Apple Loops/Apple/01 Test Pack/Test Hit.caf"), "Apple Loops", Some(0), "").unwrap();
        assert_eq!(hit.kind, crate::soundlib::Kind::OneShot);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn real_downloaded_content_scans() {
        let Some(home) = std::env::var_os("HOME") else { return };
        let dir = PathBuf::from(home).join("research-private/apple-content-test/x");
        if !dir.is_dir() {
            return;
        }
        let s = scan(&dir, None);
        assert!(s.loops() >= 90, "{s:?}");
        assert!(s.midi_loops >= 1);
        assert!(!s.exs.is_empty());
        assert!(s.exs_samples > 0 && s.exs_missing == 0, "{} found, {} missing", s.exs_samples, s.exs_missing);
        // a package's root stands for the Mac disk: the EXS instruments' samples are found there
        let mac = dir.join("MAContent10_AssetPack_0808_EXS_808HiHats/root");
        if mac.is_dir() {
            let s = scan(&mac, None);
            assert!(s.exs.len() >= 10 && s.exs_samples > 0 && s.exs_missing == 0, "{} found, {} missing", s.exs_samples, s.exs_missing);
            lg_synth::sampler::set_library_roots(vec![mac.clone()]);
            assert!(exs_sampler(&s.exs[0], 48_000.0).is_some(), "{} plays", s.exs[0].display());
        }
    }
}
