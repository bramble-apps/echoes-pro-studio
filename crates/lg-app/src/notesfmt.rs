//! Project and Track notes extras: pictures dragged in from the file manager (shown under the
//! text) and the Fonts pop-up (size, bold, fixed width) for the note being edited.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use egui::{vec2, Rect};

use crate::look;

/// The command names run here (build.rs and tool/checklist.py read this list).
#[allow(dead_code)]
pub const COMMANDS: &[&str] = &[];

/// Which note: the project's, or a track's.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Key {
    Project,
    Track(usize),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fmt {
    pub size: f32,
    pub bold: bool,
    pub mono: bool,
}

impl Default for Fmt {
    fn default() -> Self {
        Fmt { size: 13.0, bold: false, mono: false }
    }
}

impl Fmt {
    pub fn font(&self) -> egui::FontId {
        if self.mono {
            egui::FontId::monospace(self.size)
        } else if self.bold {
            look::bold(self.size)
        } else {
            look::regular(self.size)
        }
    }
}

#[derive(Default)]
struct Store {
    images: HashMap<Key, Vec<PathBuf>>,
    fmt: HashMap<Key, Fmt>,
    /// The notes body on screen (where a drop lands), and the note it shows.
    area: Option<(Rect, Key)>,
    textures: HashMap<PathBuf, Option<egui::TextureHandle>>,
}

static STORE: Mutex<Option<Store>> = Mutex::new(None);

fn with<R>(f: impl FnOnce(&mut Store) -> R) -> R {
    let mut g = STORE.lock().unwrap_or_else(|e| e.into_inner());
    f(g.get_or_insert_with(Store::default))
}

pub fn is_image(p: &Path) -> bool {
    p.extension().and_then(|e| e.to_str()).is_some_and(|e| matches!(e.to_ascii_lowercase().as_str(), "png" | "jpg" | "jpeg"))
}

pub fn add_image(k: Key, p: &Path) -> bool {
    if !is_image(p) {
        return false;
    }
    with(|s| {
        let v = s.images.entry(k).or_default();
        if !v.iter().any(|x| x == p) {
            v.push(p.to_path_buf());
        }
    });
    true
}

pub fn images(k: Key) -> Vec<PathBuf> {
    with(|s| s.images.get(&k).cloned().unwrap_or_default())
}

pub fn fmt(k: Key) -> Fmt {
    with(|s| s.fmt.get(&k).copied().unwrap_or_default())
}

pub fn set_fmt(k: Key, f: Fmt) {
    with(|s| {
        s.fmt.insert(k, f);
    });
}

/// Pictures dropped on the notes pane join that note. True when they were used.
pub fn takes_drop(ctx: &egui::Context, dropped: &[PathBuf]) -> bool {
    let Some((r, k)) = with(|s| s.area) else { return false };
    if !ctx.input(|i| i.pointer.hover_pos().or(i.pointer.latest_pos()).is_some_and(|p| r.contains(p))) {
        return false;
    }
    dropped.iter().fold(false, |any, p| add_image(k, p) | any)
}

/// Rightpane: registers where the note's body is.
pub fn register(r: Rect, k: Key) {
    with(|s| s.area = Some((r, k)));
}

/// The Fonts button's pop-up.
pub fn fonts_popup(ui: &mut egui::Ui, k: Key) {
    let mut f = fmt(k);
    let before = f;
    ui.set_min_width(170.0);
    ui.add(egui::Slider::new(&mut f.size, 9.0..=36.0).text("Size"));
    ui.checkbox(&mut f.bold, "Bold");
    ui.checkbox(&mut f.mono, "Fixed width");
    if ui.button("Reset").clicked() {
        f = Fmt::default();
    }
    if f != before {
        set_fmt(k, f);
    }
}

/// The note's pictures under its text; returns the height used.
pub fn show_images(ui: &mut egui::Ui, k: Key, width: f32) -> f32 {
    let mut used = 0.0;
    for path in images(k) {
        let tex = with(|s| {
            s.textures
                .entry(path.clone())
                .or_insert_with(|| {
                    let img = image::open(&path).ok()?.to_rgba8();
                    let (w, h) = (img.width() as usize, img.height() as usize);
                    Some(ui.ctx().load_texture(format!("note-{}", path.display()), egui::ColorImage::from_rgba_unmultiplied([w, h], img.as_raw()), egui::TextureOptions::LINEAR))
                })
                .clone()
        });
        let Some(t) = tex else { continue };
        let s = t.size_vec2();
        let k = (width / s.x).min(1.0);
        let size = vec2(s.x * k, s.y * k);
        ui.add(egui::Image::new((t.id(), size)));
        used += size.y;
    }
    used
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_pictures_join_a_note_once() {
        let k = Key::Track(77);
        assert!(add_image(k, Path::new("/x/a.PNG")));
        assert!(add_image(k, Path::new("/x/a.PNG")));
        assert!(!add_image(k, Path::new("/x/a.txt")));
        assert_eq!(images(k).len(), 1);
    }

    #[test]
    fn formatting_is_kept_per_note() {
        let k = Key::Track(78);
        assert_eq!(fmt(k), Fmt::default());
        set_fmt(k, Fmt { size: 20.0, bold: true, mono: false });
        assert_eq!(fmt(k).size, 20.0);
        assert_eq!(fmt(Key::Track(79)), Fmt::default());
    }
}
