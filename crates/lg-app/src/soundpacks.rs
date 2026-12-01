//! Sound Library Manager: third-party sample packs (a .zip or a folder) imported into
//! ~/.local/share/bramble-studio/sound-library/<Pack Name>/, remembered in
//! ~/.config/bramble-studio/sound-library.txt, and shown in the Browser under the pack's name
//! (Loops and one-shots with the tempo, key, mode, kind and instrument their names give:
//! lg_core::packname). Logic Pro ▸ Sound Library ▸ Open Sound Library Manager… / Import Sound
//! Pack…; dropping a .zip or folder on the manager imports it too. The import runs on its own
//! thread, so the window keeps drawing and shows the progress.

use crate::app::App;
use crate::soundlib::{self as sl, Item};
use egui::{Align, Color32, Layout, RichText, Sense, TextureHandle, vec2};
use std::collections::HashMap;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

pub const COMMANDS: &[&str] = &["Open Sound Library Manager…", "Import Sound Pack…"];

/// One installed pack, as the registry keeps it.
#[derive(Clone, Debug, PartialEq)]
pub struct Pack {
    pub name: String,
    pub dir: PathBuf,
    /// Unix seconds.
    pub added: u64,
    pub loops: usize,
    pub shots: usize,
    pub midi: usize,
    pub bytes: u64,
    pub cover: Option<PathBuf>,
}

// ---- the registry file

/// Where the packs' copies live.
pub fn root() -> PathBuf {
    sl::user_dir("sound-library")
}

fn registry_path() -> Option<PathBuf> {
    let base = std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from).or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))?;
    Some(base.join("bramble-studio").join("sound-library.txt"))
}

fn line_of(p: &Pack) -> String {
    format!("{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}", p.name, p.dir.display(), p.added, p.loops, p.shots, p.midi, p.bytes, p.cover.as_ref().map(|c| c.display().to_string()).unwrap_or_default())
}

fn parse_line(l: &str) -> Option<Pack> {
    let f: Vec<&str> = l.split('\t').collect();
    if f.len() < 3 || f[0].is_empty() {
        return None;
    }
    let n = |i: usize| f.get(i).and_then(|s| s.parse::<u64>().ok()).unwrap_or(0);
    Some(Pack { name: f[0].to_string(), dir: PathBuf::from(f[1]), added: n(2), loops: n(3) as usize, shots: n(4) as usize, midi: n(5) as usize, bytes: n(6), cover: f.get(7).filter(|s| !s.is_empty()).map(PathBuf::from) })
}

pub fn registry_text(packs: &[Pack]) -> String {
    packs.iter().map(|p| line_of(p) + "\n").collect()
}

pub fn registry_from_text(t: &str) -> Vec<Pack> {
    t.lines().filter_map(parse_line).collect()
}

pub fn load() -> Vec<Pack> {
    registry_path().and_then(|p| std::fs::read_to_string(p).ok()).map(|t| registry_from_text(&t)).unwrap_or_default()
}

fn save(packs: &[Pack]) {
    if let Some(p) = registry_path() {
        if let Some(d) = p.parent() {
            let _ = std::fs::create_dir_all(d);
        }
        let _ = std::fs::write(p, registry_text(packs));
    }
}

// ---- the Browser's items

fn cache() -> &'static Mutex<Option<Vec<Item>>> {
    static C: OnceLock<Mutex<Option<Vec<Item>>>> = OnceLock::new();
    C.get_or_init(|| Mutex::new(None))
}

fn invalidate() {
    if let Ok(mut c) = cache().lock() {
        *c = None;
    }
}

/// A pack's sounds, analysed with their names laid over the audio analysis.
pub fn pack_items(name: &str, dir: &Path) -> Vec<Item> {
    sl::scan_with(dir, 200_000, 16)
        .iter()
        .filter_map(|f| {
            let rel = f.parent().and_then(|p| p.strip_prefix(dir).ok()).map(|p| p.to_path_buf()).unwrap_or_default();
            let folders: Vec<String> = rel.components().map(|c| c.as_os_str().to_string_lossy().to_string()).collect();
            let mut it = sl::analyze(f, name, None, &folders.join(" "))?;
            let fr: Vec<&str> = folders.iter().map(|s| s.as_str()).collect();
            sl::apply_names(&mut it, &fr);
            Some(it)
        })
        .collect()
}

/// Every installed pack's sounds (the Browser lists them under the pack's name).
pub fn items() -> Vec<Item> {
    if let Ok(c) = cache().lock() {
        if let Some(v) = c.as_ref() {
            return v.clone();
        }
    }
    let v: Vec<Item> = load().iter().flat_map(|p| pack_items(&p.name, &p.dir)).collect();
    if let Ok(mut c) = cache().lock() {
        *c = Some(v.clone());
    }
    v
}

// ---- importing

/// Progress of one import, read by the window while the thread works.
#[derive(Default)]
pub struct Progress {
    pub total: AtomicU64,
    pub done: AtomicU64,
    pub phase: Mutex<String>,
}

impl Progress {
    fn say(&self, s: impl Into<String>) {
        if let Ok(mut p) = self.phase.lock() {
            *p = s.into();
        }
    }
}

fn is_cover_ext(p: &Path) -> bool {
    p.extension().is_some_and(|e| matches!(e.to_string_lossy().to_lowercase().as_str(), "jpg" | "jpeg" | "png"))
}

/// The pack's cover art: an image near the top of the pack (names like cover / artwork first).
pub fn find_cover(dir: &Path) -> Option<PathBuf> {
    fn walk(d: &Path, depth: u32, out: &mut Vec<PathBuf>) {
        let Ok(rd) = std::fs::read_dir(d) else { return };
        let mut v: Vec<PathBuf> = rd.flatten().map(|e| e.path()).collect();
        v.sort();
        for p in v {
            if p.is_dir() {
                if depth > 0 {
                    walk(&p, depth - 1, out);
                }
            } else if is_cover_ext(&p) {
                out.push(p);
            }
        }
    }
    let mut v = Vec::new();
    walk(dir, 2, &mut v);
    let pref = |p: &PathBuf| {
        let n = p.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
        ["cover", "artwork", "art", "folder", "logo"].iter().any(|k| n.contains(k))
    };
    v.iter().find(|p| pref(p)).or_else(|| v.first()).cloned()
}

fn dir_bytes(d: &Path) -> u64 {
    let mut n = 0;
    if let Ok(rd) = std::fs::read_dir(d) {
        for e in rd.flatten() {
            let p = e.path();
            n += if p.is_dir() { dir_bytes(&p) } else { e.metadata().map(|m| m.len()).unwrap_or(0) };
        }
    }
    n
}

fn now() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

fn copy_progress(r: &mut dyn Read, w: &mut dyn Write, prog: &Progress) -> std::io::Result<()> {
    let mut buf = vec![0u8; 256 * 1024];
    loop {
        let n = r.read(&mut buf)?;
        if n == 0 {
            return Ok(());
        }
        w.write_all(&buf[..n])?;
        prog.done.fetch_add(n as u64, Ordering::Relaxed);
    }
}

/// Files of a folder worth keeping: (path relative to the folder, size).
fn walk_folder(dir: &Path) -> Vec<(PathBuf, u64)> {
    fn go(base: &Path, d: &Path, out: &mut Vec<(PathBuf, u64)>) {
        let Ok(rd) = std::fs::read_dir(d) else { return };
        let mut v: Vec<PathBuf> = rd.flatten().map(|e| e.path()).collect();
        v.sort();
        for p in v {
            let rel = p.strip_prefix(base).unwrap_or(&p).to_path_buf();
            if lg_core::packname::is_junk(&rel.to_string_lossy()) {
                continue;
            }
            if p.is_dir() {
                go(base, &p, out);
            } else if let Ok(m) = std::fs::metadata(&p) {
                out.push((rel, m.len()));
            }
        }
    }
    let mut v = Vec::new();
    go(dir, dir, &mut v);
    v
}

/// Imports a .zip or a folder into `root`/<pack name>/, replacing a pack of the same name
/// (an update). Returns the pack with its counts. Works on the calling thread.
pub fn import(src: &Path, root: &Path, prog: &Progress) -> Result<Pack, String> {
    std::fs::create_dir_all(root).map_err(|e| format!("Can't create the sound library folder: {e}"))?;
    let is_zip = src.is_file() && src.extension().is_some_and(|e| e.eq_ignore_ascii_case("zip"));
    if !is_zip && !src.is_dir() {
        return Err("Choose a .zip file or a folder.".into());
    }
    prog.done.store(0, Ordering::Relaxed);
    prog.total.store(0, Ordering::Relaxed);
    prog.say("Reading the pack…");
    let stem = src.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
    let staging = root.join(format!(".import-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&staging);
    std::fs::create_dir_all(&staging).map_err(|e| e.to_string())?;
    let result = (|| -> Result<String, String> {
        if is_zip {
            let f = std::fs::File::open(src).map_err(|e| format!("Can't open the zip: {e}"))?;
            let mut z = zip::ZipArchive::new(f).map_err(|e| format!("That isn't a readable zip: {e}"))?;
            // the kept files, and the top folder they share
            let mut kept: Vec<(usize, PathBuf, u64)> = Vec::new();
            for i in 0..z.len() {
                let e = z.by_index(i).map_err(|e| e.to_string())?;
                if e.is_dir() {
                    continue;
                }
                let Some(rel) = e.enclosed_name() else { continue };
                if lg_core::packname::is_junk(&rel.to_string_lossy()) {
                    continue;
                }
                kept.push((i, rel, e.size()));
            }
            if kept.is_empty() {
                return Err("The zip has no files in it.".into());
            }
            let first = |p: &Path| p.components().next().map(|c| c.as_os_str().to_os_string());
            let top = first(&kept[0].1);
            let single = kept.iter().all(|k| k.1.components().count() >= 2 && first(&k.1) == top);
            let name = if single { lg_core::packname::pack_name(&top.unwrap_or_default().to_string_lossy()) } else { lg_core::packname::pack_name(&stem) };
            prog.total.store(kept.iter().map(|k| k.2).sum(), Ordering::Relaxed);
            for (n, (i, rel, _)) in kept.iter().enumerate() {
                let rel = if single { rel.components().skip(1).collect::<PathBuf>() } else { rel.clone() };
                let out = staging.join(&rel);
                if let Some(d) = out.parent() {
                    std::fs::create_dir_all(d).map_err(|e| e.to_string())?;
                }
                prog.say(format!("{} ({} of {})", rel.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default(), n + 1, kept.len()));
                let mut e = z.by_index(*i).map_err(|e| e.to_string())?;
                let mut w = std::fs::File::create(&out).map_err(|e| format!("Can't write {}: {e}", rel.display()))?;
                copy_progress(&mut e, &mut w, prog).map_err(|e| format!("Can't unpack {}: {e}", rel.display()))?;
            }
            Ok(name)
        } else {
            let files = walk_folder(src);
            if files.is_empty() {
                return Err("The folder has no files in it.".into());
            }
            prog.total.store(files.iter().map(|f| f.1).sum(), Ordering::Relaxed);
            for (n, (rel, _)) in files.iter().enumerate() {
                let out = staging.join(rel);
                if let Some(d) = out.parent() {
                    std::fs::create_dir_all(d).map_err(|e| e.to_string())?;
                }
                prog.say(format!("{} ({} of {})", rel.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default(), n + 1, files.len()));
                let mut r = std::fs::File::open(src.join(rel)).map_err(|e| e.to_string())?;
                let mut w = std::fs::File::create(&out).map_err(|e| format!("Can't write {}: {e}", rel.display()))?;
                copy_progress(&mut r, &mut w, prog).map_err(|e| format!("Can't copy {}: {e}", rel.display()))?;
            }
            // (a folder holding only one folder is that folder's pack)
            Ok(lg_core::packname::pack_name(&src.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or(stem.clone())))
        }
    })();
    let name = match result {
        Ok(n) => n,
        Err(e) => {
            let _ = std::fs::remove_dir_all(&staging);
            return Err(e);
        }
    };
    prog.say("Adding it to the library…");
    let dest = root.join(&name);
    if dest.exists() {
        std::fs::remove_dir_all(&dest).map_err(|e| format!("Can't replace the old copy of {name}: {e}"))?;
    }
    std::fs::rename(&staging, &dest).map_err(|e| format!("Can't finish the import: {e}"))?;
    prog.say("Reading its sounds…");
    let items = pack_items(&name, &dest);
    let loops = items.iter().filter(|i| i.kind == sl::Kind::Loop && !i.path.as_deref().is_some_and(sl::is_midi)).count();
    let midi = items.iter().filter(|i| i.path.as_deref().is_some_and(sl::is_midi)).count();
    let shots = items.iter().filter(|i| i.kind == sl::Kind::OneShot).count();
    Ok(Pack { name, cover: find_cover(&dest), bytes: dir_bytes(&dest), dir: dest, added: now(), loops, shots, midi })
}

/// Puts `pack` in the registry (a pack of the same name is replaced).
fn register(pack: Pack) {
    let mut v = load();
    v.retain(|p| !p.name.eq_ignore_ascii_case(&pack.name));
    v.push(pack);
    v.sort_by_key(|p| p.name.to_lowercase());
    save(&v);
    invalidate();
}

/// Deletes the pack's copy and unregisters it. Only ever deletes inside the library folder.
pub fn remove(name: &str) -> Result<(), String> {
    let mut v = load();
    let Some(p) = v.iter().find(|p| p.name == name).cloned() else { return Ok(()) };
    let inside = p.dir.starts_with(root()) && p.dir != root();
    if inside && p.dir.exists() {
        std::fs::remove_dir_all(&p.dir).map_err(|e| format!("Can't delete {}: {e}", p.dir.display()))?;
    }
    v.retain(|x| x.name != name);
    save(&v);
    invalidate();
    Ok(())
}

// ---- the window

struct Job {
    src: PathBuf,
    prog: Progress,
    result: Mutex<Option<Result<Pack, String>>>,
}

#[derive(Default)]
struct State {
    open: bool,
    packs: Vec<Pack>,
    loaded: bool,
    job: Option<Arc<Job>>,
    queue: Vec<PathBuf>,
    confirm: Option<String>,
    note: String,
    covers: HashMap<PathBuf, Option<TextureHandle>>,
    hooked: bool,
}

fn state() -> &'static Mutex<State> {
    static S: OnceLock<Mutex<State>> = OnceLock::new();
    S.get_or_init(|| Mutex::new(State::default()))
}

fn start_job(s: &mut State, src: PathBuf) {
    let job = Arc::new(Job { src: src.clone(), prog: Progress::default(), result: Mutex::new(None) });
    let j = job.clone();
    s.note.clear();
    s.job = Some(job);
    std::thread::spawn(move || {
        let r = import(&j.src, &root(), &j.prog);
        if let Ok(mut slot) = j.result.lock() {
            *slot = Some(r);
        }
    });
}

fn import_path(s: &mut State, src: PathBuf) {
    if s.job.is_some() {
        s.queue.push(src);
    } else {
        start_job(s, src);
    }
}

pub fn command(app: &mut App, name: &str) -> bool {
    match name {
        "Open Sound Library Manager…" => open(),
        "Import Sound Pack…" => {
            open();
            if !app.automated {
                pick_pack();
            }
        }
        _ => return false,
    }
    true
}

fn open() {
    if let Ok(mut s) = state().lock() {
        s.open = true;
        s.loaded = false;
    }
}

fn pick_pack() {
    if let Some(f) = kn_ui::files::FileDialog::new().set_title("Import Sound Pack").add_filter("Sound pack (.zip)", &["zip"]).pick_file()
        && let Ok(mut s) = state().lock()
    {
        import_path(&mut s, f);
    }
}

fn pick_folder() {
    if let Some(f) = kn_ui::files::FileDialog::new().set_title("Import Sound Pack Folder").pick_folder()
        && let Ok(mut s) = state().lock()
    {
        import_path(&mut s, f);
    }
}

/// A .zip or folder dropped while the manager is open imports.
pub fn takes_drop(_app: &mut App, dropped: &[PathBuf]) -> bool {
    let Ok(mut s) = state().lock() else { return false };
    if !s.open {
        return false;
    }
    let mut any = false;
    for p in dropped {
        if p.is_dir() || p.extension().is_some_and(|e| e.eq_ignore_ascii_case("zip")) {
            import_path(&mut s, p.clone());
            any = true;
        }
    }
    any
}

/// An import is running or its result isn't taken yet (snapshots wait).
pub fn busy() -> bool {
    state().lock().is_ok_and(|s| s.job.is_some() || !s.queue.is_empty())
}

pub fn human_size(b: u64) -> String {
    let b = b as f64;
    if b >= 1e9 {
        format!("{:.1} GB", b / 1e9)
    } else if b >= 1e6 {
        format!("{:.0} MB", b / 1e6)
    } else if b >= 1e3 {
        format!("{:.0} KB", b / 1e3)
    } else {
        format!("{b:.0} bytes")
    }
}

/// "30 Nov 2026" from unix seconds (UTC).
pub fn date_text(secs: u64) -> String {
    let z = (secs / 86400) as i64 + 719468;
    let era = z.div_euclid(146097);
    let doe = z.rem_euclid(146097);
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + (m <= 2) as i64;
    const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
    format!("{d} {} {y}", MONTHS[(m - 1) as usize])
}

fn cover_texture(s: &mut State, ctx: &egui::Context, path: &Path) -> Option<TextureHandle> {
    if let Some(t) = s.covers.get(path) {
        return t.clone();
    }
    let tex = (|| {
        if std::fs::metadata(path).ok()?.len() > 25_000_000 {
            return None;
        }
        let img = image::open(path).ok()?.thumbnail(160, 160).to_rgba8();
        let ci = egui::ColorImage::from_rgba_unmultiplied([img.width() as usize, img.height() as usize], img.as_raw());
        Some(ctx.load_texture(format!("pack-cover-{}", path.display()), ci, egui::TextureOptions::LINEAR))
    })();
    s.covers.insert(path.to_path_buf(), tex.clone());
    tex
}

/// A tile for a pack without cover art: a colour from its name and its initials.
fn generated_tile(ui: &mut egui::Ui, name: &str, size: f32) {
    let (r, _) = ui.allocate_exact_size(vec2(size, size), Sense::hover());
    let h = name.bytes().fold(7u32, |a, b| a.wrapping_mul(31).wrapping_add(b as u32));
    let hue = (h % 360) as f32 / 360.0;
    let col: Color32 = egui::ecolor::Hsva::new(hue, 0.45, 0.55, 1.0).into();
    ui.painter().rect_filled(r, 8.0, col);
    let initials: String = name.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).filter(|w| !w.eq_ignore_ascii_case("sample") && !w.eq_ignore_ascii_case("pack")).take(2).filter_map(|w| w.chars().next()).collect::<String>().to_uppercase();
    ui.painter().text(r.center(), egui::Align2::CENTER_CENTER, initials, crate::look::semibold(size * 0.38), Color32::WHITE);
}

fn row(ui: &mut egui::Ui, s: &mut State, p: &Pack, ask_remove: &mut Option<String>) {
    let ctx = ui.ctx().clone();
    ui.horizontal(|ui| {
        ui.set_min_height(64.0);
        let tex = p.cover.as_ref().and_then(|c| cover_texture(s, &ctx, c));
        match tex {
            Some(t) => {
                let (r, _) = ui.allocate_exact_size(vec2(60.0, 60.0), Sense::hover());
                egui::Image::new(&t).corner_radius(8.0).fit_to_exact_size(vec2(60.0, 60.0)).paint_at(ui, r);
            }
            None => generated_tile(ui, &p.name, 60.0),
        }
        ui.vertical(|ui| {
            ui.label(RichText::new(&p.name).size(14.0).strong());
            ui.label(RichText::new(format!("{} loops · {} one-shots · {} MIDI", p.loops, p.shots, p.midi)).size(12.0).color(crate::look::text_dim()));
            ui.label(RichText::new(format!("{} · Added {}", human_size(p.bytes), date_text(p.added))).size(11.0).color(crate::look::text_dim()));
        });
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if ui.button("Remove…").clicked() {
                *ask_remove = Some(p.name.clone());
            }
            if ui.button("Show in Files").clicked() {
                let _ = std::process::Command::new("xdg-open").arg(&p.dir).stdin(std::process::Stdio::null()).spawn();
            }
        });
    });
}

/// The manager (a floating window), the import's progress, and the work finishing.
pub fn window(app: &mut App, ctx: &egui::Context) {
    // (checks: LG_PACK_IMPORT=<zip or folder> opens the manager and imports it)
    let mut finished: Option<Result<Pack, String>> = None;
    {
        let Ok(mut s) = state().lock() else { return };
        if app.automated && !s.hooked {
            s.hooked = true;
            if let Some(p) = std::env::var_os("LG_PACK_IMPORT").map(PathBuf::from) {
                s.open = true;
                import_path(&mut s, p);
            }
        }
        let done = s.job.as_ref().and_then(|j| j.result.lock().ok().and_then(|mut r| r.take()));
        if let Some(r) = done {
            s.job = None;
            s.loaded = false;
            finished = Some(r);
        }
        if s.job.is_none() && !s.queue.is_empty() {
            let next = s.queue.remove(0);
            start_job(&mut s, next);
        }
    }
    if let Some(r) = finished {
        match r {
            Ok(p) => {
                let n = p.loops + p.shots + p.midi;
                let name = p.name.clone();
                register(p);
                crate::browser::ensure_loaded_pub(app);
                crate::browser::reload(app);
                app.tell(format!("Imported {name} ({n} sounds)"));
            }
            Err(e) => {
                if let Ok(mut s) = state().lock() {
                    s.note = e;
                }
            }
        }
    }
    let Ok(mut s) = state().lock() else { return };
    if !s.open {
        return;
    }
    if !s.loaded {
        s.packs = load();
        s.loaded = true;
    }
    if s.job.is_some() {
        ctx.request_repaint();
    }
    let hovering = ctx.input(|i| !i.raw.hovered_files.is_empty());
    let mut open = true;
    let mut ask_remove: Option<String> = None;
    let mut do_import = false;
    let mut do_folder = false;
    let packs = s.packs.clone();
    let st = &mut *s;
    egui::Window::new("Sound Library Manager").open(&mut open).collapsible(false).resizable(true).default_width(640.0).default_height(520.0).min_width(520.0).anchor(egui::Align2::CENTER_TOP, vec2(0.0, 90.0)).show(ctx, |ui| {
        // the big import button
        let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 56.0), Sense::click());
        let busy = st.job.is_some();
        let fill = if busy { crate::look::group_bg() } else if resp.hovered() { crate::look::accent().gamma_multiply(1.15) } else { crate::look::accent() };
        ui.painter().rect_filled(r, 10.0, fill);
        ui.painter().text(r.center() - vec2(0.0, 7.0), egui::Align2::CENTER_CENTER, "Import Sound Pack…", crate::look::semibold(18.0), Color32::WHITE);
        ui.painter().text(r.center() + vec2(0.0, 14.0), egui::Align2::CENTER_CENTER, "a .zip file, or drop a .zip or folder anywhere on this window", crate::look::semibold(11.0), Color32::WHITE.gamma_multiply(0.8));
        if resp.clicked() && !busy {
            do_import = true;
        }
        ui.horizontal(|ui| {
            if ui.add_enabled(!busy, egui::Button::new("Import Folder…")).clicked() {
                do_folder = true;
            }
        });
        if let Some(j) = &st.job {
            let total = j.prog.total.load(Ordering::Relaxed).max(1);
            let done = j.prog.done.load(Ordering::Relaxed);
            let phase = j.prog.phase.lock().map(|p| p.clone()).unwrap_or_default();
            ui.add_space(4.0);
            ui.add(egui::ProgressBar::new((done as f32 / total as f32).clamp(0.0, 1.0)).show_percentage().animate(true));
            ui.label(RichText::new(format!("Importing {}: {phase}", j.src.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default())).size(11.0).color(crate::look::text_dim()));
            if !st.queue.is_empty() {
                ui.label(RichText::new(format!("{} more waiting", st.queue.len())).size(11.0).color(crate::look::text_dim()));
            }
        }
        if !st.note.is_empty() {
            ui.add_space(4.0);
            ui.label(RichText::new(&st.note).color(Color32::from_rgb(0xe0, 0x5a, 0x4f)));
        }
        ui.add_space(6.0);
        ui.separator();
        egui::ScrollArea::vertical().id_salt("sound-packs").max_height(ui.available_height() - 40.0).auto_shrink([false, false]).show(ui, |ui| {
            if packs.is_empty() {
                ui.add_space(30.0);
                ui.vertical_centered(|ui| {
                    ui.label(RichText::new("No sound packs yet").size(15.0).strong());
                    ui.label(RichText::new("Import a pack and its loops and one-shots appear in the Browser under the pack's name.").color(crate::look::text_dim()));
                });
            }
            for p in &packs {
                row(ui, st, p, &mut ask_remove);
                ui.separator();
            }
        });
        // footer
        let total: u64 = packs.iter().map(|p| p.bytes).sum();
        ui.horizontal(|ui| {
            ui.label(RichText::new(format!("{} pack{} · {} on disk", packs.len(), if packs.len() == 1 { "" } else { "s" }, human_size(total))).color(crate::look::text_dim()));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui.button("Show Library in Files").clicked() {
                    let _ = std::fs::create_dir_all(root());
                    let _ = std::process::Command::new("xdg-open").arg(root()).stdin(std::process::Stdio::null()).spawn();
                }
            });
        });
        if hovering {
            let r = ui.min_rect().expand(6.0);
            ui.painter().rect_stroke(r, 10.0, egui::Stroke::new(3.0, crate::look::accent()), egui::StrokeKind::Inside);
        }
    });
    if let Some(name) = ask_remove {
        s.confirm = Some(name);
    }
    if let Some(name) = s.confirm.clone() {
        let info = s.packs.iter().find(|p| p.name == name).map(|p| human_size(p.bytes)).unwrap_or_default();
        let mut yes = false;
        let mut no = false;
        egui::Modal::new(egui::Id::new("sound-pack-remove")).show(ctx, |ui| {
            ui.set_width(380.0);
            ui.label(RichText::new(format!("Remove “{name}”?")).size(15.0).strong());
            ui.label(format!("Its copy in the sound library ({info}) is deleted and the pack leaves the Browser. The zip or folder you imported it from isn't touched."));
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui.button("Remove").clicked() {
                        yes = true;
                    }
                    if ui.button("Cancel").clicked() {
                        no = true;
                    }
                });
            });
        });
        if yes || no {
            s.confirm = None;
        }
        if yes {
            if let Err(e) = remove(&name) {
                s.note = e;
            }
            s.loaded = false;
            drop(s);
            crate::browser::ensure_loaded_pub(app);
            crate::browser::reload(app);
            app.tell(format!("Removed {name}"));
            return;
        }
    }
    if !open {
        s.open = false;
    }
    drop(s);
    if do_import {
        pick_pack();
    }
    if do_folder {
        pick_folder();
    }
}

// ---- headless check (bramble-studio --pack-check <zip or folder>)

/// Imports a pack the way the window does and prints what registered: for a script, with
/// XDG_DATA_HOME / XDG_CONFIG_HOME pointing at scratch folders.
pub fn check(src: &Path) -> i32 {
    let prog = Progress::default();
    let t0 = std::time::Instant::now();
    // (the audio files the source holds, counted from the zip's own listing)
    let expected: Vec<String> = if src.is_dir() {
        walk_folder(src).into_iter().map(|f| f.0.to_string_lossy().to_string()).filter(|n| sl::is_audio(Path::new(n)) || sl::is_midi(Path::new(n))).collect()
    } else {
        let Ok(f) = std::fs::File::open(src) else { return 2 };
        let Ok(z) = zip::ZipArchive::new(f) else { return 2 };
        z.file_names().filter_map(|n| n.ok().map(|c| c.to_string())).filter(|n| !n.ends_with('/') && !lg_core::packname::is_junk(&n) && (sl::is_audio(Path::new(&n)) || sl::is_midi(Path::new(&n)))).collect()
    };
    let pack = match import(src, &root(), &prog) {
        Ok(p) => p,
        Err(e) => {
            println!("import failed: {e}");
            return 1;
        }
    };
    println!("imported {:?} in {:.1} s: {} on disk, {} loops / {} one-shots / {} MIDI, cover {:?}", pack.name, t0.elapsed().as_secs_f32(), human_size(pack.bytes), pack.loops, pack.shots, pack.midi, pack.cover.as_ref().and_then(|c| c.file_name()));
    register(pack.clone());
    // (the second import is an update, not a duplicate)
    let again = import(src, &root(), &Progress::default()).map(register).is_ok();
    let packs = load();
    println!("re-import as update: {} (packs registered after two imports: {})", if again && packs.len() == 1 { "ok" } else { "FAILED" }, packs.len());
    let items = items();
    println!("items registered: {} of {} audio files", items.len(), expected.len());
    println!("items under the pack name in the Browser: {} of {}", items.iter().filter(|i| i.pack == pack.name).count(), expected.len());
    // tempo and key from the names, checked against a plain scan of each name
    let (mut bpm_n, mut bpm_ok, mut key_n, mut key_ok, mut loop_n, mut loop_ok) = (0, 0, 0, 0, 0, 0);
    for it in &items {
        let name = it.path.as_ref().and_then(|p| p.file_stem()).map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
        if let Some((before, after)) = name.split_once(" BPM") {
            bpm_n += 1;
            let want: Option<f64> = before.rsplit(' ').next().and_then(|n| n.parse().ok());
            if want.is_some() && it.bpm == want {
                bpm_ok += 1;
            }
            let t: Vec<&str> = after.split_whitespace().collect();
            if t.len() >= 2 && matches!(t[1], "Min" | "Maj") {
                key_n += 1;
                if it.key.as_deref() == Some(t[0]) && it.minor == (t[1] == "Min") {
                    key_ok += 1;
                }
            }
            loop_n += 1;
            if it.kind == sl::Kind::Loop {
                loop_ok += 1;
            }
        }
    }
    println!("loops with BPM in the name: BPM right {bpm_ok} of {bpm_n}, kind Loop {loop_ok} of {loop_n}");
    println!("loops with a key in the name: key and mode right {key_ok} of {key_n}");
    let bracket: Vec<&Item> = items.iter().filter(|i| i.path.as_ref().and_then(|p| p.file_stem()).is_some_and(|s| s.to_string_lossy().ends_with(')'))).collect();
    println!("one-shots with a bracketed key: key found {} of {}", bracket.iter().filter(|i| i.key.is_some() && i.kind == sl::Kind::OneShot).count(), bracket.len());
    let shots = items.iter().filter(|i| i.kind == sl::Kind::OneShot).count();
    println!("kinds: {} loops, {} one-shots", items.len() - shots, shots);
    // the preview path: the same decoder the Browser's preview uses
    for (label, want) in [("loop", sl::Kind::Loop), ("one-shot", sl::Kind::OneShot)] {
        match items.iter().find(|i| i.kind == want).and_then(|i| i.path.as_ref()) {
            Some(p) => {
                let s = crate::audio::load_audio(p);
                let peak = s.as_ref().map(|v| v.iter().fold(0f32, |a, b| a.max(b.abs()))).unwrap_or(0.0);
                println!("preview {label} {:?}: {} samples, peak {:.2} -> {}", p.file_name().unwrap_or_default(), s.as_ref().map_or(0, |v| v.len()), peak, if peak > 0.0 { "plays" } else { "FAILED" });
            }
            None => println!("preview {label}: none found"),
        }
    }
    0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn registry_round_trips() {
        let p = Pack { name: "A - B Pack".into(), dir: "/x/y".into(), added: 5, loops: 1, shots: 2, midi: 3, bytes: 99, cover: Some("/x/y/c.png".into()) };
        let q = Pack { cover: None, name: "Z".into(), ..p.clone() };
        assert_eq!(registry_from_text(&registry_text(&[p.clone(), q.clone()])), vec![p, q]);
    }

    #[test]
    fn dates() {
        assert_eq!(date_text(0), "1 Jan 1970");
    }
}
