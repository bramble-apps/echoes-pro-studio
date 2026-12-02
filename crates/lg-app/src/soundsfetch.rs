//! Downloads Echoes' sampled-instrument library (the release's sounds archive, in parts) from inside the app:
//! the manifest, every part (resumed when interrupted, each checked by size and SHA-256), the parts joined, the
//! whole checked again, unpacked into the sounds folder (lg_sounds::default_dir) and used at once. The same
//! steps as crates/lg-sounds/fetch.sh, which stays for developers. Everything runs on its own thread; the
//! window (`window`) only reads the progress. No shell-outs, per-OS folders (lg_sounds::data_home).

use crate::app::App;
use sha2::{Digest, Sha256};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

pub const COMMANDS: &[&str] = &["Download Sounds…"];

const BASE: &str = "https://github.com/bramble-apps/echoes-pro-studio/releases/download/v0.1.1-alpha";
const MANIFEST: &str = "echoes-sounds.sha256";

#[derive(Default)]
struct Shared {
    phase: Mutex<String>,
    done: AtomicU64,
    total: AtomicU64,
    paused: AtomicBool,
    cancel: AtomicBool,
    finished: AtomicBool,
    result: Mutex<Option<Result<PathBuf, String>>>,
}

struct Ui {
    job: Option<Arc<Shared>>,
    open: bool,
    /// Launch check ran this session (don't ask again).
    auto_done: bool,
}

impl Ui {
    fn open_launch_prompt(&mut self, later_exists: bool) -> bool {
        if self.auto_done {
            return self.open;
        }
        self.auto_done = true;
        if later_exists {
            return false;
        }
        self.open = true;
        true
    }
}

static UI: Mutex<Ui> = Mutex::new(Ui { job: None, open: false, auto_done: false });

fn ui() -> std::sync::MutexGuard<'static, Ui> {
    UI.lock().unwrap_or_else(|e| e.into_inner())
}

/// The file whose presence means "Download later" was chosen (no download prompt at launch).
fn later_file() -> Option<PathBuf> {
    Some(lg_sounds::config_home()?.join("bramble-studio/sounds-download-later"))
}

fn save_later_at(path: &Path) -> std::io::Result<()> {
    if let Some(d) = path.parent() {
        std::fs::create_dir_all(d)?;
    }
    std::fs::write(path, "later")
}

fn mark_later(app: &mut App) {
    if let Some(f) = later_file()
        && let Err(e) = save_later_at(&f)
    {
        app.tell(format!("Couldn't save download preference: {e}"));
    }
}

fn clear_later(app: &mut App) {
    if let Some(f) = later_file()
        && let Err(e) = std::fs::remove_file(&f)
        && e.kind() != std::io::ErrorKind::NotFound
    {
        app.tell(format!("Couldn't clear download preference: {e}"));
    }
}

fn staging(dest: &Path) -> PathBuf {
    dest.with_file_name(".sounds-download")
}

fn set_phase(sh: &Shared, s: impl Into<String>) {
    *sh.phase.lock().unwrap_or_else(|e| e.into_inner()) = s.into();
}

fn check(sh: &Shared) -> Result<(), String> {
    while sh.paused.load(Ordering::Relaxed) && !sh.cancel.load(Ordering::Relaxed) {
        std::thread::sleep(Duration::from_millis(100));
    }
    if sh.cancel.load(Ordering::Relaxed) { Err("cancelled".into()) } else { Ok(()) }
}

fn hex(h: impl AsRef<[u8]>) -> String {
    h.as_ref().iter().map(|b| format!("{b:02x}")).collect()
}

fn agent() -> ureq::Agent {
    ureq::Agent::config_builder().timeout_connect(Some(Duration::from_secs(20))).timeout_recv_response(Some(Duration::from_secs(40))).user_agent("echoes-pro-studio").build().into()
}

fn get_text(url: &str) -> Result<String, String> {
    let mut r = agent().get(url).call().map_err(|e| format!("{url}: {e}"))?.into_body();
    r.read_to_string().map_err(|e| e.to_string())
}

fn sha256_file(path: &Path, sh: &Shared, base: u64) -> Result<String, String> {
    let mut f = std::fs::File::open(path).map_err(|e| e.to_string())?;
    let mut h = Sha256::new();
    let mut buf = vec![0u8; 1 << 20];
    let mut n = 0u64;
    loop {
        check(sh)?;
        let k = f.read(&mut buf).map_err(|e| e.to_string())?;
        if k == 0 {
            break;
        }
        h.update(&buf[..k]);
        n += k as u64;
        sh.done.store(base + n, Ordering::Relaxed);
    }
    Ok(hex(h.finalize()))
}

/// One request for the rest of `path` (a Range request when part of it is there).
fn fetch_once(url: &str, path: &Path, size: u64, base: u64, sh: &Shared) -> Result<(), String> {
    let have = std::fs::metadata(path).map(|m| m.len()).unwrap_or(0);
    let mut req = agent().get(url);
    if have > 0 {
        req = req.header("Range", format!("bytes={have}-"));
    }
    let resp = req.call().map_err(|e| e.to_string())?;
    let resumed = resp.status().as_u16() == 206;
    let mut f = std::fs::OpenOptions::new().create(true).write(true).append(resumed && have > 0).truncate(!(resumed && have > 0)).open(path).map_err(|e| e.to_string())?;
    let mut have = if resumed { have } else { 0 };
    let mut r = resp.into_body().into_reader();
    let mut buf = vec![0u8; 256 * 1024];
    loop {
        check(sh)?;
        let k = r.read(&mut buf).map_err(|e| e.to_string())?;
        if k == 0 {
            break;
        }
        f.write_all(&buf[..k]).map_err(|e| format!("writing {}: {e}", path.display()))?;
        have += k as u64;
        sh.done.store(base + have.min(size), Ordering::Relaxed);
    }
    if have < size {
        return Err("the connection closed early".into());
    }
    Ok(())
}

fn fetch_part(url: &str, path: &Path, size: u64, base: u64, sh: &Shared) -> Result<(), String> {
    let mut tries = 0;
    loop {
        let have = std::fs::metadata(path).map(|m| m.len()).unwrap_or(0);
        if have == size {
            sh.done.store(base + size, Ordering::Relaxed);
            return Ok(());
        }
        if have > size {
            let _ = std::fs::remove_file(path);
            continue;
        }
        check(sh)?;
        if let Err(e) = fetch_once(url, path, size, base, sh) {
            if e == "cancelled" {
                return Err(e);
            }
            tries += 1;
            if tries >= 6 {
                return Err(format!("download failed: {e}"));
            }
            set_phase(sh, format!("Connection lost, trying again ({tries})…"));
            for _ in 0..(10 * tries) {
                check(sh)?;
                std::thread::sleep(Duration::from_millis(200));
            }
        }
    }
}

struct Counting<'a, R> {
    inner: R,
    sh: &'a Shared,
}

impl<R: Read> Read for Counting<'_, R> {
    fn read(&mut self, b: &mut [u8]) -> std::io::Result<usize> {
        if self.sh.cancel.load(Ordering::Relaxed) {
            return Err(std::io::Error::other("cancelled"));
        }
        let n = self.inner.read(b)?;
        self.sh.done.fetch_add(n as u64, Ordering::Relaxed);
        Ok(n)
    }
}

fn run(dest: &Path, base_url: &str, sh: &Shared) -> Result<PathBuf, String> {
    let stage = staging(dest);
    std::fs::create_dir_all(&stage).map_err(|e| format!("{}: {e}", stage.display()))?;
    set_phase(sh, "Reading the list of files…");
    let m = lg_sounds::manifest::parse(&get_text(&format!("{base_url}/{MANIFEST}"))?)?;
    let n = m.parts.len();
    let tar_path = stage.join("sounds.tar");
    let prog = stage.join("joined");
    let mut joined: usize = std::fs::read_to_string(&prog).ok().and_then(|t| t.trim().parse().ok()).unwrap_or(0).min(n);
    sh.total.store(m.parts.iter().map(|p| p.size).sum(), Ordering::Relaxed);
    sh.done.store(m.parts[..joined].iter().map(|p| p.size).sum(), Ordering::Relaxed);

    // download and check the parts not yet joined
    let mut base: u64 = m.parts[..joined].iter().map(|p| p.size).sum();
    for (i, p) in m.parts.iter().enumerate().skip(joined) {
        let path = stage.join(&p.name);
        set_phase(sh, format!("Downloading part {} of {n}", i + 1));
        fetch_part(&format!("{base_url}/{}", p.name), &path, p.size, base, sh)?;
        set_phase(sh, format!("Checking part {} of {n}", i + 1));
        if sha256_file(&path, sh, base)? != p.sha256 {
            let _ = std::fs::remove_file(&path);
            return Err(format!("{}: checksum mismatch (deleted, try again)", p.name));
        }
        base += p.size;
    }

    // join (each part is deleted once it is in the archive; `joined` says how many are)
    set_phase(sh, "Joining the parts…");
    let mut tar = std::fs::OpenOptions::new().create(true).read(true).write(true).truncate(false).open(&tar_path).map_err(|e| e.to_string())?;
    let have: u64 = m.parts[..joined].iter().map(|p| p.size).sum();
    tar.set_len(have).map_err(|e| e.to_string())?;
    tar.seek(SeekFrom::End(0)).map_err(|e| e.to_string())?;
    for (i, p) in m.parts.iter().enumerate().skip(joined) {
        let path = stage.join(&p.name);
        let mut src = std::fs::File::open(&path).map_err(|e| format!("{}: {e}", p.name))?;
        let mut buf = vec![0u8; 1 << 20];
        loop {
            check(sh)?;
            let k = src.read(&mut buf).map_err(|e| e.to_string())?;
            if k == 0 {
                break;
            }
            tar.write_all(&buf[..k]).map_err(|e| e.to_string())?;
        }
        tar.sync_all().map_err(|e| e.to_string())?;
        drop(src);
        std::fs::write(&prog, (i + 1).to_string()).map_err(|e| e.to_string())?;
        let _ = std::fs::remove_file(&path);
        joined = i + 1;
    }
    drop(tar);
    set_phase(sh, "Checking the whole archive…");
    sh.total.store(m.whole.size, Ordering::Relaxed);
    if std::fs::metadata(&tar_path).map(|x| x.len()).unwrap_or(0) != m.whole.size || sha256_file(&tar_path, sh, 0)? != m.whole.sha256 {
        let _ = std::fs::remove_dir_all(&stage);
        return Err("the joined archive doesn't match its checksum (cleared, try again)".into());
    }

    // unpack (the archive holds one top-level folder, bramble-sounds-<version>/)
    set_phase(sh, "Unpacking…");
    sh.done.store(0, Ordering::Relaxed);
    let x = stage.join("x");
    let _ = std::fs::remove_dir_all(&x);
    std::fs::create_dir_all(&x).map_err(|e| e.to_string())?;
    let f = std::fs::File::open(&tar_path).map_err(|e| e.to_string())?;
    let mut ar = tar::Archive::new(Counting { inner: std::io::BufReader::with_capacity(1 << 20, f), sh });
    ar.set_preserve_permissions(false);
    ar.set_unpack_xattrs(false);
    ar.set_overwrite(true);
    for e in ar.entries().map_err(|e| e.to_string())? {
        check(sh)?;
        let mut e = e.map_err(|e| e.to_string())?;
        e.unpack_in(&x).map_err(|e| format!("unpacking: {e}"))?;
    }
    let src = std::fs::read_dir(&x)
        .map_err(|e| e.to_string())?
        .flatten()
        .map(|d| d.path())
        .find(|p| p.join("VERSION").is_file())
        .ok_or("unexpected archive layout")?;

    // install: the library's entries replace the same-named ones in the sounds folder (anything else there stays)
    std::fs::create_dir_all(dest).map_err(|e| e.to_string())?;
    for d in std::fs::read_dir(&src).map_err(|e| e.to_string())?.flatten() {
        let to = dest.join(d.file_name());
        if to.is_dir() {
            let _ = std::fs::remove_dir_all(&to);
        } else {
            let _ = std::fs::remove_file(&to);
        }
        std::fs::rename(d.path(), &to).map_err(|e| format!("installing {}: {e}", to.display()))?;
    }
    let _ = std::fs::remove_dir_all(&stage);
    lg_sounds::locate(dest)?;
    Ok(dest.to_path_buf())
}

fn start_job(base_url: String) {
    let Some(dest) = lg_sounds::default_dir() else {
        let sh = Arc::new(Shared::default());
        *sh.result.lock().unwrap() = Some(Err("no folder for the sounds on this computer".into()));
        sh.finished.store(true, Ordering::Relaxed);
        ui().job = Some(sh);
        return;
    };
    let sh = Arc::new(Shared::default());
    let t = sh.clone();
    std::thread::Builder::new()
        .name("sounds-download".into())
        .spawn(move || {
            let r = run(&dest, &base_url, &t);
            *t.result.lock().unwrap_or_else(|e| e.into_inner()) = Some(r);
            t.finished.store(true, Ordering::Relaxed);
        })
        .ok();
    ui().job = Some(sh);
}

/// The menu command: Sound Library ▸ Download Sounds…
pub fn command(app: &mut App, name: &str) -> bool {
    if name != "Download Sounds…" {
        return false;
    }
    clear_later(app);
    if lg_sounds::installed() && lg_sounds::default_dir().is_some_and(|d| lg_sounds::root().is_some_and(|r| r == d.as_path())) {
        app.tell("The sounds are already installed.");
        return true;
    }
    if !app.automated {
        let mut u = ui();
        u.open = true;
        let idle = u.job.as_ref().is_none_or(|j| j.finished.load(Ordering::Relaxed));
        drop(u);
        if idle {
            start_job(BASE.to_string());
        }
    }
    true
}

/// At launch, when the sounds aren't installed and "Download later" wasn't chosen: opens the
/// confirmation prompt, once, without starting the download.
pub fn prompt_at_launch(app: &App) -> bool {
    if app.automated || std::env::var_os("BRAMBLE_SOUNDS").is_some() || lg_sounds::installed() {
        return false;
    }
    let later = later_file().is_some_and(|f| f.exists());
    ui().open_launch_prompt(later)
}

fn gb(b: u64) -> String {
    format!("{:.2} GB", b as f64 / 1e9)
}

fn sounds_window() -> egui::Window<'static> {
    egui::Window::new("Echoes Sounds")
        .collapsible(false)
        .resizable(false)
        .order(egui::Order::Foreground)
        .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, -60.0))
}

fn prompt_window(app: &mut App, ctx: &egui::Context) {
    let mut pick = 0u8; // 1 download, 2 later, 3 locate
    sounds_window().show(ctx, |ui| {
        ui.set_width(380.0);
        ui.label("Download the Echoes sounds (2.1 GB: sampled instruments and loops)?");
        ui.label(egui::RichText::new("You can also download them later from Sound Library ▸ Download Sounds…").color(crate::look::text_dim()));
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            if ui.button("Download").clicked() {
                pick = 1;
            }
            if ui.button("Download later").clicked() {
                pick = 2;
            }
            // (a library already on this computer, e.g. on another drive)
            if ui.button("Locate…").clicked() {
                pick = 3;
            }
        });
    });
    match pick {
        1 => {
            clear_later(app);
            start_job(BASE.to_string());
            ctx.request_repaint();
        }
        2 => {
            mark_later(app);
            let mut u = ui();
            u.open = false;
            u.job = None;
        }
        3 => {
            if let Some(d) = kn_ui::files::FileDialog::new().set_title("Locate Sound Library").pick_folder() {
                match lg_sounds::locate(&d) {
                    Ok(()) => {
                        ui().open = false;
                        crate::browser::reload(app);
                    }
                    Err(e) => app.tell(e),
                }
            }
        }
        _ => {}
    }
}

fn apply_job_action(app: &mut App, sh: &Shared, action: u8) {
    match action {
        1 => {
            let p = sh.paused.load(Ordering::Relaxed);
            sh.paused.store(!p, Ordering::Relaxed);
        }
        2 | 3 => {
            sh.cancel.store(true, Ordering::Relaxed);
            if action == 2 {
                if let Some(d) = lg_sounds::default_dir() {
                    let _ = std::fs::remove_dir_all(staging(&d));
                }
            } else {
                mark_later(app);
            }
            let mut u = ui();
            u.open = false;
            u.job = None;
        }
        4 => {
            ui().job = None;
            start_job(BASE.to_string());
        }
        5 => {
            let mut u = ui();
            u.open = false;
            u.job = None;
        }
        6 => {
            if let Some(d) = kn_ui::files::FileDialog::new().set_title("Locate Sound Library").pick_folder() {
                match lg_sounds::locate(&d) {
                    Ok(()) => {
                        let mut u = ui();
                        u.open = false;
                        u.job = None;
                        drop(u);
                        crate::browser::reload(app);
                    }
                    Err(e) => app.tell(e),
                }
            }
        }
        _ => {}
    }
}

fn job_window(app: &mut App, ctx: &egui::Context, sh: &Arc<Shared>) {
    let finished = sh.finished.load(Ordering::Relaxed);
    let result = if finished { sh.result.lock().unwrap_or_else(|e| e.into_inner()).clone() } else { None };
    let mut action = 0u8; // 1 pause/resume, 2 cancel, 3 later, 4 retry, 5 close, 6 locate
    sounds_window().show(ctx, |ui| {
        ui.set_width(380.0);
        match &result {
            None => {
                ui.label("Downloading Echoes sounds (2.1 GB)…");
                let (done, total) = (sh.done.load(Ordering::Relaxed), sh.total.load(Ordering::Relaxed));
                let frac = if total > 0 { (done as f32 / total as f32).clamp(0.0, 1.0) } else { 0.0 };
                ui.add(egui::ProgressBar::new(frac).text(if total > 0 { format!("{} of {}", gb(done), gb(total)) } else { String::new() }));
                let phase = sh.phase.lock().unwrap_or_else(|e| e.into_inner()).clone();
                let paused = sh.paused.load(Ordering::Relaxed);
                ui.label(if paused { "Paused".to_string() } else { phase });
                ui.horizontal(|ui| {
                    if ui.button(if paused { "Resume" } else { "Pause" }).clicked() {
                        action = 1;
                    }
                    if ui.button("Cancel").clicked() {
                        action = 2;
                    }
                    if ui.button("Download later").clicked() {
                        action = 3;
                    }
                });
            }
            Some(Ok(_)) => {
                ui.label("The Echoes sounds are installed.");
                if ui.button("OK").clicked() {
                    action = 5;
                }
            }
            Some(Err(e)) => {
                ui.label(egui::RichText::new(e).color(ui.visuals().error_fg_color));
                ui.horizontal(|ui| {
                    if ui.button("Try again").clicked() {
                        action = 4;
                    }
                    if ui.button("Locate…").clicked() {
                        action = 6;
                    }
                    if ui.button("Download later").clicked() {
                        action = 3;
                    }
                });
            }
        }
    });
    if !finished {
        ctx.request_repaint_after(Duration::from_millis(200));
    }
    apply_job_action(app, sh, action);
    if matches!(result, Some(Ok(_))) && action != 5 {
        crate::browser::reload(app);
        app.tell("The Echoes sounds are installed.");
        let mut u = ui();
        u.open = false;
        u.job = None;
    }
}

/// Each frame: the sounds prompt or download window while it is open. Returns whether it is showing.
pub fn window(app: &mut App, ctx: &egui::Context) -> bool {
    let (job, open) = {
        let u = ui();
        (u.job.clone(), u.open)
    };
    if !open {
        return false;
    }
    match job {
        None => prompt_window(app, ctx),
        Some(sh) => job_window(app, ctx, &sh),
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn launch_prompt_opens_without_starting_download() {
        let mut state = Ui { job: None, open: false, auto_done: false };
        assert!(state.open_launch_prompt(false));
        assert!(state.open);
        assert!(state.auto_done);
        assert!(state.job.is_none());
    }

    #[test]
    fn launch_prompt_does_not_reopen_after_dismissal() {
        let mut state = Ui { job: None, open: false, auto_done: false };
        assert!(state.open_launch_prompt(false));
        state.open = false;
        assert!(!state.open_launch_prompt(false));
        assert!(!state.open);
        assert!(state.job.is_none());
    }

    #[test]
    fn launch_prompt_skipped_when_later_marker_exists() {
        let mut state = Ui { job: None, open: false, auto_done: false };
        assert!(!state.open_launch_prompt(true));
        assert!(!state.open);
        assert!(state.auto_done);
        assert!(state.job.is_none());
    }

    #[test]
    fn save_later_writes_marker_and_propagates_errors() {
        let dir = std::env::temp_dir().join(format!("echoes-soundsfetch-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let marker = dir.join("bramble-studio/sounds-download-later");
        save_later_at(&marker).unwrap();
        assert_eq!(std::fs::read_to_string(&marker).unwrap(), "later");

        let blocked = marker.join("cannot-create-under-file");
        assert!(save_later_at(&blocked).is_err());

        std::fs::remove_dir_all(&dir).unwrap();
    }
}
