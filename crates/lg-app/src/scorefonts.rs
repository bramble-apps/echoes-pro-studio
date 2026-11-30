//! Fonts for the Score's text: any font installed on the computer can be a text style's family
//! (loaded on first use, drawn on screen and embedded in printing / PDF), and Logic's Fonts
//! window, opened by double-clicking a style's example in the Text Styles window or with
//! Functions ▸ Text Attributes ▸ Fonts… for the selected text object (which then gets a style of
//! its own, as a text object with a font changed by hand).

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Mutex;

use lg_core::score::TextStyle;

use crate::app::App;

pub const COMMANDS: &[&str] = &["Fonts…"];

/// The families Studio has built in (as the text style family strings; "" is Sfera).
pub const BUILT_IN: [&str; 3] = ["", "Monospace", "Bravura"];

/// A font file's family name (its name without the style part), for regular faces only:
/// "DejaVuSans.ttf" "Lato-Regular.otf" → Some; "Lato-Bold.ttf" → None.
pub fn family_of_file(file: &str) -> Option<String> {
    let lower = file.to_lowercase();
    if !(lower.ends_with(".ttf") || lower.ends_with(".otf")) {
        return None;
    }
    let stem = &file[..file.len() - 4];
    let (base, style) = match stem.rsplit_once('-') {
        Some((b, s)) => (b, s.to_lowercase()),
        None => (stem, String::new()),
    };
    if !matches!(style.as_str(), "" | "regular" | "roman" | "book") || base.is_empty() {
        return None;
    }
    let l = base.to_lowercase();
    if ["bold", "italic", "oblique", "light", "thin", "black", "medium", "condensed"].iter().any(|w| l.ends_with(w)) {
        return None;
    }
    Some(base.replace('_', " "))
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
        } else if let Some(n) = p.file_name().and_then(|n| n.to_str()).and_then(family_of_file) {
            if !BUILT_IN.contains(&n.as_str()) && !out.iter().any(|x| x.0 == n) {
                out.push((n, p));
            }
        }
    }
}

/// The fonts installed on the computer (family, file), once per run, by name.
pub fn installed() -> &'static [(String, PathBuf)] {
    static LIST: std::sync::OnceLock<Vec<(String, PathBuf)>> = std::sync::OnceLock::new();
    LIST.get_or_init(|| {
        let mut out = Vec::new();
        for d in font_dirs() {
            scan(&d, 4, &mut out);
        }
        out.sort_by_key(|x| x.0.to_lowercase());
        out
    })
}

/// Every family a text style can use: the built-in ones, then the installed ones.
pub fn families() -> Vec<String> {
    let mut v: Vec<String> = BUILT_IN.iter().map(|s| s.to_string()).collect();
    v.extend(installed().iter().map(|x| x.0.clone()));
    v
}

/// What a family string shows as ("" is Sfera, Studio's text font).
pub fn shown(family: &str) -> &str {
    if family.is_empty() { "Sfera" } else { family }
}

/// Installed fonts loaded into egui: family → (bytes, ready to draw with).
static LOADED: Mutex<Option<HashMap<String, (&'static [u8], bool)>>> = Mutex::new(None);

fn egui_family(name: &str) -> egui::FontFamily {
    egui::FontFamily::Name(format!("sys:{name}").into())
}

/// Loads the installed fonts `wanted` (text style families) that aren't loaded yet; a font is
/// drawn with from the frame after egui has it.
pub fn sync<'a>(ctx: &egui::Context, wanted: impl Iterator<Item = &'a str>) {
    let Ok(mut g) = LOADED.lock() else { return };
    let map = g.get_or_insert_with(HashMap::new);
    for w in wanted {
        if BUILT_IN.contains(&w) || map.contains_key(w) {
            continue;
        }
        let Some((_, path)) = installed().iter().find(|x| x.0 == w) else { continue };
        let Ok(bytes) = std::fs::read(path) else { continue };
        if ab_glyph::FontRef::try_from_slice(&bytes).is_err() {
            continue;
        }
        let bytes: &'static [u8] = Box::leak(bytes.into_boxed_slice());
        use egui::epaint::text::{FontInsert, FontPriority, InsertFontFamily};
        let fam = egui_family(w);
        ctx.add_font(FontInsert::new(&format!("lg-sys-{w}"), egui::FontData::from_static(bytes), vec![InsertFontFamily { family: fam.clone(), priority: FontPriority::Highest }]));
        // (characters the font lacks: Studio's text font)
        ctx.add_font(FontInsert::new("lg-sys-fallback", egui::FontData::from_static(crate::look::REGULAR), vec![InsertFontFamily { family: fam, priority: FontPriority::Lowest }]));
        map.insert(w.to_string(), (bytes, false));
    }
    let pending: Vec<String> = map.iter().filter(|x| !x.1 .1).map(|x| x.0.clone()).collect();
    if pending.is_empty() {
        return;
    }
    let have = ctx.fonts(|f| f.definitions().families.keys().cloned().collect::<Vec<_>>());
    for n in pending {
        if have.contains(&egui_family(&n)) {
            if let Some(x) = map.get_mut(&n) {
                x.1 = true;
            }
        }
    }
    ctx.request_repaint();
}

/// The egui family to draw an installed font in (None: not installed or not loaded yet).
pub fn family(name: &str) -> Option<egui::FontFamily> {
    let g = LOADED.lock().ok()?;
    g.as_ref()?.get(name).filter(|x| x.1).map(|_| egui_family(name))
}

/// An installed font's bytes by its egui family (for the PDF writer).
pub fn bytes(f: &egui::FontFamily) -> Option<&'static [u8]> {
    let egui::FontFamily::Name(n) = f else { return None };
    let name = n.strip_prefix("sys:")?;
    LOADED.lock().ok()?.as_ref()?.get(name).map(|x| x.0)
}

// ---- the Fonts window ------------------------------------------------------------------------

/// What the Fonts window edits: a text style (by name), or a text object (track id, symbol).
#[derive(Clone, Debug, PartialEq)]
pub enum Target {
    Style(String),
    Symbol(u64, usize),
}

fn win_id() -> egui::Id {
    egui::Id::unique("lg-score-fonts-win")
}

pub fn open(ctx: &egui::Context, t: Target) {
    ctx.data_mut(|d| d.insert_temp(win_id(), Some(t)));
}

fn target(ctx: &egui::Context) -> Option<Target> {
    ctx.data(|d| d.get_temp::<Option<Target>>(win_id())).flatten()
}

/// The style a target uses now.
fn style_of(app: &App, t: &Target) -> Option<TextStyle> {
    let sc = &app.project.as_ref()?.score;
    let styles = sc.styles();
    let name = match t {
        Target::Style(n) => n.clone(),
        Target::Symbol(id, k) => {
            let s = sc.track(*id)?.symbols.get(*k)?;
            if s.style.is_empty() { default_style_of(s.kind).to_string() } else { s.style.clone() }
        }
    };
    styles.into_iter().find(|s| s.name == name)
}

/// The default style of a text object kind (Logic's: Lyric for lyrics, Chord Root for chords,
/// Plain Text otherwise).
fn default_style_of(kind: lg_core::score::SymbolKind) -> &'static str {
    use lg_core::score::SymbolKind as K;
    match kind {
        K::Lyric => "Lyric",
        K::Chord => "Chord Root",
        _ => "Plain Text",
    }
}

/// Applies a font change: a style is changed in place; a text object gets a style of its own
/// ("<style> 1", "<style> 2" …, a user style) unless it has one already.
pub fn apply(app: &mut App, t: &Target, new: TextStyle) {
    let Some(old) = style_of(app, t) else { return };
    if old == new {
        return;
    }
    app.checkpoint("Fonts");
    let Some(p) = app.project.as_mut() else { return };
    match t {
        Target::Style(_) => p.score.set_style(new),
        Target::Symbol(id, k) => {
            let own = old.name.clone();
            let shared = p.score.tracks.values().flat_map(|ts| ts.symbols.iter()).filter(|s| s.style == own).count() > 1 || lg_core::score::DEFAULT_STYLES.iter().any(|d| d.0 == own);
            let name = if shared {
                let mut n = 1;
                let names: Vec<String> = p.score.styles().into_iter().map(|s| s.name).collect();
                while names.contains(&format!("{own} {n}")) {
                    n += 1;
                }
                format!("{own} {n}")
            } else {
                own
            };
            p.score.set_style(TextStyle { name: name.clone(), ..new });
            if let Some(s) = p.score.track_mut(*id).symbols.get_mut(*k) {
                s.style = name;
            }
        }
    }
    app.after_edit();
}

/// Draws the Fonts window when open.
pub fn window(app: &mut App, ctx: &egui::Context) {
    let Some(t) = target(ctx) else { return };
    let Some(st) = style_of(app, &t) else {
        open_none(ctx);
        return;
    };
    sync(ctx, std::iter::once(st.family.as_str()));
    let mut s = st.clone();
    let mut open = true;
    let title = match &t {
        Target::Style(n) => format!("Fonts: {n}"),
        Target::Symbol(..) => "Fonts".to_string(),
    };
    egui::Window::new(title).id(win_id()).open(&mut open).collapsible(false).resizable(true).default_size(egui::vec2(460.0, 320.0)).show(ctx, |ui| {
        ui.horizontal_top(|ui| {
            ui.vertical(|ui| {
                ui.label(egui::RichText::new("Family").strong());
                egui::ScrollArea::vertical().id_salt("fam").max_height(200.0).min_scrolled_width(180.0).show(ui, |ui| {
                    for f in families() {
                        if ui.add(egui::Button::selectable(s.family == f, shown(&f))).clicked() {
                            s.family = f.clone();
                        }
                    }
                });
            });
            ui.vertical(|ui| {
                ui.label(egui::RichText::new("Typeface").strong());
                for (k, n) in ["Regular", "Italic", "Bold", "Bold Italic"].iter().enumerate() {
                    let on = (s.bold, s.italic) == (k >= 2, k % 2 == 1);
                    if ui.add(egui::Button::selectable(on, *n)).clicked() {
                        s.bold = k >= 2;
                        s.italic = k % 2 == 1;
                    }
                }
                ui.checkbox(&mut s.underline, "Underline");
            });
            ui.vertical(|ui| {
                ui.label(egui::RichText::new("Size").strong());
                ui.add(egui::DragValue::new(&mut s.size).range(4.0..=96.0).speed(0.2).suffix(" pt"));
                for z in [9.0, 10.0, 12.0, 14.0, 18.0, 24.0, 36.0] {
                    if ui.add(egui::Button::selectable(s.size == z, format!("{z:.0}"))).clicked() {
                        s.size = z;
                    }
                }
            });
        });
        ui.separator();
        let mut rt = egui::RichText::new("The quick brown fox").font(crate::score::style_font(&s, 9.0));
        if s.italic {
            rt = rt.italics();
        }
        if s.underline {
            rt = rt.underline();
        }
        ui.label(rt);
    });
    if s != st {
        sync(ctx, std::iter::once(s.family.as_str()));
        apply(app, &t, s);
    }
    if !open {
        open_none(ctx);
    }
}

fn open_none(ctx: &egui::Context) {
    ctx.data_mut(|d| d.insert_temp::<Option<Target>>(win_id(), None));
}

/// Functions ▸ Text Attributes ▸ Fonts…: the selected text object's font (else the Text
/// Styles' Plain Text), while the Score has key focus.
pub fn command(app: &mut App, ctx: &egui::Context, name: &str) -> bool {
    if !COMMANDS.contains(&name) {
        return false;
    }
    let score = crate::focus::keymap_focus(app, ctx) == crate::keymap::Focus::Score;
    let sel = crate::score::state(ctx).sel_symbol;
    if !score && sel.is_none() {
        return false;
    }
    open(ctx, sel.map_or(Target::Style("Plain Text".into()), |(id, k)| Target::Symbol(id, k)));
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn regular_faces_name_their_family() {
        assert_eq!(family_of_file("DejaVuSans.ttf").as_deref(), Some("DejaVuSans"));
        assert_eq!(family_of_file("Lato-Regular.otf").as_deref(), Some("Lato"));
        assert_eq!(family_of_file("Lato-Bold.ttf"), None);
        assert_eq!(family_of_file("DejaVuSans-BoldOblique.ttf"), None);
        assert_eq!(family_of_file("LiberationSerifItalic.ttf"), None);
        assert_eq!(family_of_file("notes.txt"), None);
        assert_eq!(families()[..3], ["", "Monospace", "Bravura"]);
        assert!(family("NoSuchFont").is_none());
    }

    #[test]
    fn a_text_object_gets_its_own_style_from_the_fonts_window() {
        let mut app = crate::tm::test_app();
        let mut p = lg_core::Project::default();
        p.score.track_mut(7).symbols.push(lg_core::score::Symbol { kind: lg_core::score::SymbolKind::Text, text: "Allegro".into(), ..Default::default() });
        p.score.track_mut(7).symbols.push(lg_core::score::Symbol { kind: lg_core::score::SymbolKind::Text, text: "dolce".into(), ..Default::default() });
        app.project = Some(p);
        let t = Target::Symbol(7, 0);
        let mut s = style_of(&app, &t).unwrap();
        assert_eq!(s.name, "Plain Text");
        s.size = 20.0;
        s.family = "Monospace".into();
        apply(&mut app, &t, s);
        let sc = &app.project.as_ref().unwrap().score;
        let own = sc.track(7).unwrap().symbols[0].style.clone();
        assert_eq!(own, "Plain Text 1");
        assert!(sc.track(7).unwrap().symbols[1].style.is_empty(), "the other object keeps its style");
        let st = sc.styles().into_iter().find(|x| x.name == own).unwrap();
        assert_eq!((st.size, st.family.as_str()), (20.0, "Monospace"));
        assert!(!app.undo.is_empty());
        // a style edited in place
        let mut ps = style_of(&app, &Target::Style("Plain Text".into())).unwrap();
        ps.bold = true;
        apply(&mut app, &Target::Style("Plain Text".into()), ps);
        assert!(app.project.as_ref().unwrap().score.styles().iter().any(|x| x.name == "Plain Text" && x.bold));
    }
}
