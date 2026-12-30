//! Alchemist's preset library: factory recipes, the user's Save As files, and Logic Alchemy
//! presets found on disk (the user's own library; nothing Apple is shipped). One load path
//! initializes the instrument, applies the preset, and clears leftover samples.

use std::path::{Path, PathBuf};
use std::sync::Mutex;

use lg_dsp::Plugin;

use crate::app::App;
use crate::instwin;

/// A Logic Alchemy preset found on disk.
#[derive(Clone, Debug)]
pub struct LogicPreset {
    pub name: String,
    pub path: PathBuf,
    pub library: String,
}

static LOGIC: Mutex<Option<Vec<LogicPreset>>> = Mutex::new(None);
static SEEDED: Mutex<bool> = Mutex::new(false);
static NO_SEED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Leaves the preset database on disk alone (for programs' own tests).
pub fn without_seeding() {
    NO_SEED.store(true, std::sync::atomic::Ordering::Relaxed);
}

fn home() -> PathBuf {
    std::env::var_os("HOME").map(PathBuf::from).unwrap_or_default()
}

/// Folders that may hold Logic Alchemy presets.
fn logic_roots() -> Vec<(String, PathBuf)> {
    let mut v = Vec::new();
    let h = home();
    v.push(("User".into(), h.join("Music/Audio Music Apps/Plug-In Settings/Alchemy")));
    v.push(("Logic".into(), PathBuf::from("/Library/Application Support/Logic/Plug-In Settings/Alchemy")));
    v.push(("Logic".into(), h.join("Library/Application Support/Logic/Plug-In Settings/Alchemy")));
    v.push(("Logic".into(), PathBuf::from("/Library/Application Support/Logic/Alchemy")));
    if let Some(lib) = crate::soundimport::library() {
        v.push(("Logic".into(), lib.root.join("Library/Application Support/Logic/Plug-In Settings/Alchemy")));
        v.push(("Logic".into(), lib.root.join("Plug-In Settings/Alchemy")));
        for a in &lib.alchemy {
            v.push(("Logic".into(), lib.root.join(a)));
        }
    }
    v
}

fn looks_like_preset(bytes: &[u8]) -> bool {
    bytes.windows(14).any(|w| w == b"<alchemypreset")
}

fn walk(dir: &Path, library: &str, out: &mut Vec<LogicPreset>, depth: u32) {
    if depth == 0 {
        return;
    }
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    for e in rd.flatten() {
        let p = e.path();
        if p.is_dir() {
            let name = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            if name == "Alchemy Samples" || name == "Samples" {
                continue;
            }
            walk(&p, library, out, depth - 1);
            continue;
        }
        let ext = p.extension().and_then(|x| x.to_str()).unwrap_or("").to_ascii_lowercase();
        if !matches!(ext.as_str(), "acp" | "pst" | "aaz" | "txt") {
            continue;
        }
        let Ok(meta) = std::fs::metadata(&p) else { continue };
        if meta.len() > 8_000_000 {
            continue;
        }
        let Ok(bytes) = std::fs::read(&p) else { continue };
        if !looks_like_preset(&bytes) {
            continue;
        }
        let stem = p.file_stem().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        if stem.is_empty() {
            continue;
        }
        out.push(LogicPreset { name: stem, path: p, library: library.to_string() });
    }
}

fn scan_logic() -> Vec<LogicPreset> {
    let mut v = Vec::new();
    for (lib, root) in logic_roots() {
        if root.is_dir() {
            walk(&root, &lib, &mut v, 6);
        }
    }
    v.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()).then(a.path.cmp(&b.path)));
    v.dedup_by(|a, b| a.path == b.path);
    v
}

pub fn logic_files() -> Vec<LogicPreset> {
    logic_presets()
}

fn logic_presets() -> Vec<LogicPreset> {
    let mut g = LOGIC.lock().unwrap_or_else(|e| e.into_inner());
    if g.is_none() {
        *g = Some(scan_logic());
    }
    g.clone().unwrap_or_default()
}

/// Display name when `name` is already used: `Name (tag)`.
fn qualify(name: &str, tag: &str, taken: &[String]) -> String {
    if taken.iter().any(|n| n == name) {
        format!("{name} ({tag})")
    } else {
        name.to_string()
    }
}

/// Display name for a Logic preset: the file stem, qualified when it collides.
fn logic_label(p: &LogicPreset, taken: &[String]) -> String {
    qualify(&p.name, &p.library, taken)
}

fn user_label(name: &str, factory: &[String]) -> String {
    qualify(name, "User", factory)
}

/// Every preset the Browse library lists: factory, user Save As, then Logic files.
pub fn names() -> Vec<String> {
    seed_once();
    names_now()
}

fn names_now() -> Vec<String> {
    let factory: Vec<String> = lg_synth::alchemy_presets::names().into_iter().map(str::to_string).collect();
    let mut v = factory.clone();
    for (n, _) in crate::pluginwin::saved_settings("Alchemy") {
        let n = user_label(&n, &factory);
        if !v.iter().any(|x| x == &n) {
            v.push(n);
        }
    }
    let taken = v.clone();
    for p in logic_presets() {
        let n = logic_label(&p, &taken);
        if !v.iter().any(|x| x == &n) {
            v.push(n);
        }
    }
    v
}

/// User Save As names (writable).
pub fn user_names() -> Vec<String> {
    crate::pluginwin::saved_settings("Alchemy").into_iter().map(|(n, _)| n).collect()
}

pub fn is_user(name: &str) -> bool {
    let factory: Vec<String> = lg_synth::alchemy_presets::names().into_iter().map(str::to_string).collect();
    user_names().iter().any(|n| n == name || user_label(n, &factory) == name)
}

/// Refresh Library: factory metadata, user files and Logic folders scanned again.
pub fn refresh() {
    *LOGIC.lock().unwrap_or_else(|e| e.into_inner()) = None;
    *SEEDED.lock().unwrap_or_else(|e| e.into_inner()) = false;
    crate::alchpresets::refresh();
    seed_once();
}

fn seed_once() {
    if cfg!(test) || NO_SEED.load(std::sync::atomic::Ordering::Relaxed) {
        return;
    }
    let mut g = SEEDED.lock().unwrap_or_else(|e| e.into_inner());
    if *g {
        return;
    }
    *g = true;
    drop(g);
    seed_meta();
}

fn seed_meta() {
    crate::alchpresets::edit_db(|db| {
        for m in lg_synth::alchemy_presets::all_meta() {
            let e = db.presets.entry(m.name.to_string()).or_default();
            if e.library.is_empty() || (e.library == "User" && e.designer == crate::alchpresets::UNKNOWN_ARTIST && e.category.is_empty()) {
                e.category = m.category.into();
                e.sub = m.sub.into();
                e.designer = "Echoes".into();
                e.library = "Alchemist".into();
                e.attrs.insert("Articulation".into(), vec![m.articulation.into()]);
                e.attrs.insert("Genre".into(), vec![m.genre.into()]);
                e.attrs.insert("Timbre".into(), vec![m.timbre.into()]);
            } else if e.library.is_empty() {
                e.library = "Alchemist".into();
            }
        }
        let factory: Vec<String> = lg_synth::alchemy_presets::names().into_iter().map(str::to_string).collect();
        let taken: Vec<String> = factory.iter().cloned().chain(user_names().into_iter().map(|n| user_label(&n, &factory))).collect();
        for p in logic_presets() {
            let n = logic_label(&p, &taken);
            let e = db.presets.entry(n).or_default();
            if e.library.is_empty() || (e.library == "User" && e.category.is_empty()) {
                e.library = p.library.clone();
                if e.designer.is_empty() {
                    e.designer = crate::alchpresets::UNKNOWN_ARTIST.into();
                }
            }
        }
    });
}

fn clear_audio(app: &mut App, t: usize) {
    if let Some(id) = instwin::track_id(app, t) {
        app.inst.alch_audio.remove(&id);
        app.inst.alch_zones.remove(&id);
    }
    instwin::with_inst(app, t, |a: &mut lg_synth::alchemy::Alchemy| {
        a.clear_granular_sample();
        a.set_zones(std::sync::Arc::new(Default::default()));
    });
}

fn apply_pairs(app: &mut App, t: usize, name: &str, pairs: &[(u32, f32)]) {
    let Some((params, vals)) = instwin::values(app, t) else { return };
    let given: std::collections::HashMap<u32, f32> = pairs.iter().copied().collect();
    let changed: Vec<(u32, f32)> = lg_synth::alchemy_presets::init_pairs(&params).into_iter().map(|(id, v)| (id, given.get(&id).copied().unwrap_or(v))).zip(vals).filter(|((_, v), cur)| (*v - *cur).abs() > 1e-6).map(|(p, _)| p).collect();
    instwin::set_params(app, t, &changed);
    if let Some(id) = instwin::track_id(app, t) {
        app.inst.synth_setting.insert(id, name.to_string());
    }
}

fn extract_text(bytes: &[u8]) -> Vec<u8> {
    if let Some(i) = bytes.windows(14).position(|w| w == b"<alchemypreset") {
        bytes[i..].to_vec()
    } else {
        bytes.to_vec()
    }
}

fn sample_roots(preset: &Path) -> Vec<PathBuf> {
    let mut v = Vec::new();
    if let Some(d) = preset.parent() {
        v.push(d.to_path_buf());
        v.push(d.join("Samples"));
    }
    v.push(home().join("Music/Audio Music Apps/Alchemy Samples"));
    v.push(PathBuf::from("/Library/Application Support/Logic/Alchemy Samples"));
    if let Some(dir) = crate::pluginwin::settings_dir("Alchemy") {
        v.push(dir.join("Alchemy Samples"));
    }
    if let Some(lib) = crate::soundimport::library() {
        v.extend(lib.alchemy.iter().map(|a| lib.root.join(a)));
        v.push(lib.root.clone());
    }
    v
}

fn resolve_sample(file: &str, preset: &Path) -> Option<PathBuf> {
    let file = file.trim();
    if file.is_empty() {
        return None;
    }
    let p = Path::new(file);
    if p.is_file() {
        return Some(p.to_path_buf());
    }
    let name = p.file_name()?;
    for root in sample_roots(preset) {
        let cand = root.join(file);
        if cand.is_file() {
            return Some(cand);
        }
        let cand = root.join(name);
        if cand.is_file() {
            return Some(cand);
        }
        // Logic paths often start with Alchemy/Samples/...
        if let Some(rest) = file.strip_prefix("Alchemy/Samples/").or_else(|| file.strip_prefix("Alchemy Samples/")) {
            let cand = root.join(rest);
            if cand.is_file() {
                return Some(cand);
            }
        }
    }
    lg_synth::sampler::reroot(p)
}

fn load_samples(app: &mut App, t: usize, state: &[u8], preset: &Path) {
    let mut doc = lg_synth::alchemy_zones::ZoneDoc::default();
    let mut any = false;
    for s in 0..4usize {
        let Some(file) = lg_synth::logic_state::text_value(state, "SFile", s) else { continue };
        let Some(path) = resolve_sample(&file, preset) else { continue };
        let Ok(audio) = lg_synth::wav::read_audio(&path) else { continue };
        let gran = lg_synth::logic_state::text_nth(state, "SGrOn", s as u8, false).unwrap_or(0.0) >= 0.5;
        let spec = lg_synth::logic_state::text_nth(state, "SSpOn", s as u8, false).unwrap_or(0.0) >= 0.5;
        if gran || spec {
            if let Some(id) = instwin::track_id(app, t) {
                app.inst.alch_audio.insert(id, (path.clone(), std::sync::Arc::new(audio.clone())));
            }
            instwin::with_inst(app, t, |a: &mut lg_synth::alchemy::Alchemy| crate::alchemywin::apply(&audio, a));
            doc.src[s].path = Some(path);
            any = true;
        } else {
            let ch: Vec<Vec<f32>> = audio.channels.clone();
            let za = std::sync::Arc::new(lg_synth::alchemy_zones::ZAudio { ch, rate: audio.rate as f32 });
            let name = path.file_stem().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "Sample".into());
            let _ = doc.src[s].import(vec![lg_synth::alchemy_zones::ImportFile { name, path: Some(path), audio: za, root: Some(60) }], lg_synth::alchemy_zones::Mapping::Pitch, false);
            any = true;
        }
    }
    if any {
        crate::alchemywin::store_zones(app, t, doc);
        instwin::bump(app, t);
    }
}

fn apply_logic(app: &mut App, t: usize, name: &str, path: &Path) -> bool {
    let Ok(bytes) = std::fs::read(path) else { return false };
    if !looks_like_preset(&bytes) {
        return false;
    }
    let text = extract_text(&bytes);
    let mut state = vec![0u8; 210];
    state.extend_from_slice(&text);
    // the values it gives, read back from an instrument of our own at the initial settings
    let mut a = lg_synth::alchemy::Alchemy::new(48000.0);
    for (id, v) in lg_synth::alchemy_presets::init_pairs(a.params()) {
        a.set(id, v);
    }
    lg_synth::logic_state::apply(&mut a, lg_synth::logic_state::Kind::Alchemy, &state);
    let pairs: Vec<(u32, f32)> = a.params().iter().map(|p| (p.id, a.get(p.id))).collect();
    instwin::checkpoint(app, t, "Load Setting");
    clear_audio(app, t);
    instwin::set_params(app, t, &crate::alchglobal::adjust(&pairs));
    if let Some(id) = instwin::track_id(app, t) {
        app.inst.synth_setting.insert(id, name.to_string());
    }
    load_samples(app, t, &state, path);
    true
}

/// Loads a Logic Alchemy preset file.
pub fn load_file(app: &mut App, t: usize, path: &Path) -> bool {
    let name = path.file_stem().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    apply_logic(app, t, &name, path)
}

/// Loads a factory, user or Logic preset.
pub fn load(app: &mut App, t: usize, name: &str) -> bool {
    if let Some(pairs) = lg_synth::alchemy_presets::setting(name) {
        instwin::checkpoint(app, t, "Load Setting");
        clear_audio(app, t);
        apply_pairs(app, t, name, &crate::alchglobal::adjust(&pairs));
        return true;
    }
    let factory: Vec<String> = lg_synth::alchemy_presets::names().into_iter().map(str::to_string).collect();
    if let Some((file_name, path)) = crate::pluginwin::saved_settings("Alchemy").into_iter().find(|(n, _)| user_label(n, &factory) == name || n == name)
        && let Some(pairs) = crate::pluginwin::read_setting(&path)
    {
        instwin::checkpoint(app, t, "Load Setting");
        clear_audio(app, t);
        apply_pairs(app, t, name, &crate::alchglobal::adjust(&pairs));
        // Save Consolidated samples beside the user preset
        if let Some(dir) = crate::pluginwin::settings_dir("Alchemy") {
            let folder = dir.join(format!("{file_name} Samples"));
            if folder.is_dir()
                && let Some(f) = std::fs::read_dir(&folder).ok().and_then(|rd| rd.flatten().map(|e| e.path()).find(|p| p.is_file()))
                && let Ok(a) = lg_synth::wav::read_audio(&f)
            {
                if let Some(id) = instwin::track_id(app, t) {
                    app.inst.alch_audio.insert(id, (f, std::sync::Arc::new(a.clone())));
                }
                instwin::with_inst(app, t, |al: &mut lg_synth::alchemy::Alchemy| crate::alchemywin::apply(&a, al));
                instwin::bump(app, t);
            }
        }
        return true;
    }
    let taken: Vec<String> = factory.iter().cloned().chain(user_names().into_iter().map(|n| user_label(&n, &factory))).collect();
    if let Some(p) = logic_presets().into_iter().find(|p| logic_label(p, &taken) == name) {
        return apply_logic(app, t, name, &p.path);
    }
    false
}

/// Next / previous preset in Browse order (alphabetical, as the library lists them).
pub fn step(app: &mut App, t: usize, by: i32) {
    let mut list = names();
    list.sort_by_key(|n| n.to_lowercase());
    step_in(app, t, &list, by);
}

/// Next / previous preset in `list` (the current Browse choices).
pub fn step_in(app: &mut App, t: usize, list: &[String], by: i32) {
    if list.is_empty() {
        return;
    }
    let cur = crate::synthui::setting_name(app, t);
    let next = match list.iter().position(|n| *n == cur) {
        Some(i) => (i as i32 + by).rem_euclid(list.len() as i32) as usize,
        None if by > 0 => 0,
        None => list.len() - 1,
    };
    load(app, t, &list[next]);
}

/// Scan a folder for Logic Alchemy presets (tests).
#[cfg(test)]
pub fn scan_dir(dir: &Path) -> Vec<LogicPreset> {
    let mut v = Vec::new();
    walk(dir, "Logic", &mut v, 4);
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_alchemypreset_text_in_a_folder() {
        let dir = std::env::temp_dir().join(format!("alch-lib-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("Night Pad.acp"), "<alchemypreset>\nName = Night Pad\nSOn = 1\n").unwrap();
        std::fs::write(dir.join("readme.txt"), "not a preset").unwrap();
        let found = scan_dir(&dir);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].name, "Night Pad");
        let wrapped = b"XXXX<alchemypreset>\nName = X\n";
        assert!(extract_text(wrapped).starts_with(b"<alchemypreset"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn missing_sample_is_not_resolved() {
        assert!(resolve_sample("Alchemy/Samples/Missing/Nowhere.wav", Path::new("/tmp/none.acp")).is_none());
    }

    #[test]
    fn factory_names_are_listed() {
        assert!(lg_synth::alchemy_presets::names().len() >= 100);
        assert!(lg_synth::alchemy_presets::is_factory("Night Circuit Bass"));
        let listed = names();
        assert!(listed.len() >= 100);
        assert_eq!(&listed[..lg_synth::alchemy_presets::names().len()], lg_synth::alchemy_presets::names().iter().map(|s| s.to_string()).collect::<Vec<_>>().as_slice());
    }
}
