//! The Score's symbol font (Logic: Project Settings > Score > Global > Symbol Font): the
//! built-in font (Bravura) or an external SMuFL font installed on the computer (Bravura,
//! Petaluma, Leland, Sebastian …), for display and print.

use std::path::PathBuf;
use std::sync::Mutex;

/// The setting's key and its built-in value.
pub const KEY: &str = "Score / Global / Symbol Font:";
pub const BUILT_IN: &str = "Built-in";

/// SMuFL music fonts Studio looks for among the installed fonts (their file names).
const SMUFL: [&str; 9] = ["Bravura", "Petaluma", "Leland", "Sebastian", "Gootville", "Leipzig", "Finale Maestro", "Finale Broadway", "MuseJazz"];

/// The external font in use: its name and its bytes (kept for the PDF writer).
static CURRENT: Mutex<Option<(String, &'static [u8])>> = Mutex::new(None);

/// Whether a font file's name makes it one of the SMuFL fonts (its family name).
pub fn smufl_name(file: &str) -> Option<&'static str> {
    let stem = file.rsplit_once('.').map_or(file, |x| x.0).replace(['-', '_'], " ");
    let lower = stem.to_lowercase();
    SMUFL.iter().copied().find(|n| lower == n.to_lowercase() || lower == format!("{} regular", n.to_lowercase()))
}

fn font_dirs() -> Vec<PathBuf> {
    let mut v = Vec::new();
    if let Some(h) = std::env::var_os("HOME").map(PathBuf::from) {
        v.push(h.join(".local/share/fonts"));
        v.push(h.join(".fonts"));
    }
    v.push("/usr/share/fonts".into());
    v.push("/usr/local/share/fonts".into());
    v
}

fn scan(dir: &std::path::Path, depth: usize, out: &mut Vec<(String, PathBuf)>) {
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    for e in rd.flatten() {
        let p = e.path();
        if p.is_dir() {
            if depth > 0 {
                scan(&p, depth - 1, out);
            }
        } else if let Some(name) = p.file_name().and_then(|n| n.to_str()) {
            let ext_ok = name.to_lowercase().ends_with(".otf") || name.to_lowercase().ends_with(".ttf");
            if let (true, Some(n)) = (ext_ok, smufl_name(name)) {
                if !out.iter().any(|x| x.0 == n) {
                    out.push((n.to_string(), p));
                }
            }
        }
    }
}

/// The SMuFL fonts installed on the computer (name, file), once per run.
pub fn installed() -> &'static [(String, PathBuf)] {
    static LIST: std::sync::OnceLock<Vec<(String, PathBuf)>> = std::sync::OnceLock::new();
    LIST.get_or_init(|| {
        let mut out = Vec::new();
        for d in font_dirs() {
            scan(&d, 4, &mut out);
        }
        out.sort();
        out
    })
}

/// The Symbol Font pop-up's choices.
pub fn choices() -> Vec<String> {
    let mut v = vec![BUILT_IN.to_string()];
    v.extend(installed().iter().map(|x| x.0.clone()));
    v
}

/// The external font's bytes for the PDF writer (None: the built-in font).
pub fn external_bytes() -> Option<&'static [u8]> {
    CURRENT.lock().ok()?.as_ref().map(|x| x.1)
}

/// The font family the Score draws its music symbols in.
pub fn family() -> egui::FontFamily {
    if external_bytes().is_some() { egui::FontFamily::Name("music-ext".into()) } else { egui::FontFamily::Name("bravura".into()) }
}

/// Follows the setting: loads the chosen installed font into the music family (the built-in
/// font stays behind it for any symbol it lacks), or goes back to the built-in one.
pub fn sync(ctx: &egui::Context, chosen: &str) {
    let mut cur = match CURRENT.lock() {
        Ok(c) => c,
        Err(_) => return,
    };
    let now = cur.as_ref().map_or(BUILT_IN, |x| x.0.as_str());
    if now == chosen || (chosen.is_empty() && cur.is_none()) {
        return;
    }
    let Some((_, path)) = installed().iter().find(|x| x.0 == chosen) else {
        *cur = None;
        return;
    };
    let Ok(bytes) = std::fs::read(path) else {
        *cur = None;
        return;
    };
    let bytes: &'static [u8] = Box::leak(bytes.into_boxed_slice());
    use egui::epaint::text::{FontInsert, FontPriority, InsertFontFamily};
    let fam = egui::FontFamily::Name("music-ext".into());
    ctx.add_font(FontInsert::new(&format!("lg-music-{chosen}"), egui::FontData::from_static(bytes), vec![InsertFontFamily { family: fam.clone(), priority: FontPriority::Highest }]));
    ctx.add_font(FontInsert::new("lg-music-fallback", egui::FontData::from_static(crate::look::BRAVURA), vec![InsertFontFamily { family: fam, priority: FontPriority::Lowest }]));
    *cur = Some((chosen.to_string(), bytes));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn smufl_names() {
        assert_eq!(smufl_name("Leland.otf"), Some("Leland"));
        assert_eq!(smufl_name("Petaluma-Regular.otf"), Some("Petaluma"));
        assert_eq!(smufl_name("DejaVuSans.ttf"), None);
        assert_eq!(choices()[0], BUILT_IN);
        assert!(external_bytes().is_none());
    }
}
