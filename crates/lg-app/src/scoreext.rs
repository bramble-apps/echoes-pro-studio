//! More Score project settings (Project Settings ▸ Score): Global (Slash Spacing, Alternate
//! repeat symbols, Font-specific spacing, Allow alias/loop editing, Fill gaps, Breve),
//! Clefs & Signatures (Time Signature size and warnings, Octave Symbols: texts, font, Follow
//! staff size, Line), Layout (Bar Start / End Spacing) and Chords & Grids (Grid Font). The values
//! are project settings (keys "Score / <pane> / <label>"); `Ext` is what the drawing code reads
//! (set once a frame by scorelayout::set_opts).

use crate::app::App;
use crate::projsettings::{set, Values};
use std::cell::RefCell;

const G: &str = "Score / Global / ";
const C: &str = "Score / Clefs & Signatures / ";
const L: &str = "Score / Layout / ";
const CG: &str = "Score / Chords & Grids / ";

pub const BREVES: [&str; 5] = ["Default (no breve)", "Breve 1 (box)", "Breve 2 (two bars)", "Breve 3 (round)", "Breve 4 (round, two bars)"];
pub const OCT_LINES: [&str; 3] = ["Solid", "Dashed", "Dotted"];
pub const METER_SIZES: [&str; 7] = ["Regular", "50 %", "75 %", "100 %", "125 %", "150 %", "200 %"];
pub const FONTS: [&str; 3] = ["Sfera", "Monospace", "Bravura"];
/// The octave symbols' fields: key label, default text.
pub const OCT_FIELDS: [(&str, &str); 5] = [("+8", "8"), ("-8", "8"), ("0", ""), ("+15", "15"), ("-15", "15")];

/// The keys without a Project Settings row and their defaults.
const EXTRA: &[(&str, &str)] = &[
    ("Score / Global / Slash Spacing:", "0"),
    ("Score / Global / Alternate repeat symbols", "0"),
    ("Score / Global / Font-specific spacing and positioning", "0"),
    ("Score / Global / Allow alias/loop editing", "0"),
    ("Score / Global / Fill gaps", "0"),
    ("Score / Global / Breve:", "Default (no breve)"),
    ("Score / Clefs & Signatures / Show grace note accidentals", "1"),
    ("Score / Clefs & Signatures / Time Signature Display warnings at line breaks", "1"),
    ("Score / Clefs & Signatures / Time Signature Size:", "Regular"),
    ("Score / Clefs & Signatures / Time Signature Size (double system):", "Regular"),
    ("Score / Clefs & Signatures / Octave Font:", "Sfera"),
    ("Score / Clefs & Signatures / Octave Follow staff size", "1"),
    ("Score / Clefs & Signatures / Octave Line:", "Solid"),
    ("Score / Layout / Bar Start Spacing:", "0"),
    ("Score / Layout / Bar End Spacing:", "0"),
    ("Score / Chords & Grids / Grid Font:", "Sfera"),
    ("Score / Tablature / Palm Mute text", "P.M."),
    ("Score / Tablature / Let Ring text", "let ring"),
    ("Score / Tablature / Slap text", "S"),
    ("Score / Tablature / Palm Mute size", "10"),
    ("Score / Tablature / Let Ring size", "10"),
    ("Score / Tablature / Slap size", "12"),
    ("Score / Tablature / Markings Font:", "Sfera"),
    ("Score / Tablature / Markings Line:", "Dashed"),
    ("Score / Tablature / Up Strum Style:", "Arrow"),
    ("Score / Tablature / Down Strum Style:", "Arrow"),
];

pub const STRUM_STYLES: [&str; 3] = ["Arrow", "Line", "Bracket"];
pub const TAB_NAMES: [&str; 3] = ["Palm Mute", "Let Ring", "Slap"];
/// The Part box's Tablature Markings: (symbol key, name).
pub const TAB_PARTS: [(&str, &str); 10] = [("su", "Up Strum"), ("sd", "Down Strum"), ("pm", "Palm Mute"), ("lr", "Let Ring"), ("slap", "Slap"), ("tie", "Tab Tie"), ("slide", "Slide"), ("bend", "Bend"), ("ho", "Hammer-on"), ("po", "Pull-off")];

/// The default of a key this file owns (Values::get falls back to it).
pub fn default_of(k: &str) -> Option<String> {
    own_default(k).or_else(|| crate::projext::default_of(k))
}

fn own_default(k: &str) -> Option<String> {
    if let Some(d) = EXTRA.iter().find(|e| e.0 == k) {
        return Some(d.1.to_string());
    }
    if let Some(l) = k.strip_prefix(C).and_then(|r| r.strip_prefix("Octave ")).and_then(|r| r.strip_suffix(" text")) {
        return OCT_FIELDS.iter().find(|f| f.0 == l).map(|f| f.1.to_string());
    }
    crate::scoremeaning::default_of(k).map(str::to_string)
}

/// A key this file (or the MIDI Meaning table) owns: Import Project Settings moves them with the
/// Score pane.
pub fn is_extra(k: &str) -> bool {
    own_default(k).is_some()
}

/// What the drawing reads.
#[derive(Clone, Debug, PartialEq)]
pub struct Ext {
    /// Staff spaces between beat slashes (0: each at its beat's place).
    pub slash_spacing: f32,
    pub alt_repeats: bool,
    pub font_specific: bool,
    pub allow_alias: bool,
    pub fill_gaps: bool,
    pub breve: usize,
    pub grace_acc: bool,
    pub meter_warn: bool,
    /// Meter size factors: (one staff, grand staff).
    pub meter: (f32, f32),
    pub oct_text: [String; 5],
    pub oct_font: String,
    pub oct_follow: bool,
    pub oct_line: usize,
    /// Staff spaces added before the first note and after the last note of a bar.
    pub bar_start: f32,
    pub bar_end: f32,
    pub grid_font: String,
    /// Tablature markings: names, sizes, font, line (OCT_LINES index), strum styles (up, down).
    pub tab_names: [String; 3],
    pub tab_sizes: [f32; 3],
    pub tab_font: String,
    pub tab_line: usize,
    pub strum: [usize; 2],
}

fn meter_factor(s: &str) -> f32 {
    match s.trim_end_matches(" %").parse::<f32>() {
        Ok(p) => p / 100.0,
        Err(_) => 1.0,
    }
}

pub fn ext(v: &Values) -> Ext {
    let on = |k: &str| v.on(&format!("{G}{k}"));
    let c = |k: &str| v.get(&format!("{C}{k}"));
    Ext {
        slash_spacing: v.num(&format!("{G}Slash Spacing:")).clamp(0.0, 20.0),
        alt_repeats: on("Alternate repeat symbols"),
        font_specific: on("Font-specific spacing and positioning"),
        allow_alias: on("Allow alias/loop editing"),
        fill_gaps: on("Fill gaps"),
        breve: BREVES.iter().position(|b| *b == v.get(&format!("{G}Breve:"))).unwrap_or(0),
        grace_acc: v.on(&format!("{C}Show grace note accidentals")),
        meter_warn: v.on(&format!("{C}Time Signature Display warnings at line breaks")),
        meter: (meter_factor(&c("Time Signature Size:")), meter_factor(&c("Time Signature Size (double system):"))),
        oct_text: std::array::from_fn(|i| c(&format!("Octave {} text", OCT_FIELDS[i].0))),
        oct_font: c("Octave Font:"),
        oct_follow: v.on(&format!("{C}Octave Follow staff size")),
        oct_line: OCT_LINES.iter().position(|l| *l == c("Octave Line:")).unwrap_or(0),
        bar_start: v.num(&format!("{L}Bar Start Spacing:")).clamp(0.0, 30.0),
        bar_end: v.num(&format!("{L}Bar End Spacing:")).clamp(0.0, 30.0),
        grid_font: v.get(&format!("{CG}Grid Font:")),
        tab_names: std::array::from_fn(|i| v.get(&format!("Score / Tablature / {} text", TAB_NAMES[i]))),
        tab_sizes: std::array::from_fn(|i| v.num(&format!("Score / Tablature / {} size", TAB_NAMES[i])).clamp(4.0, 48.0)),
        tab_font: v.get("Score / Tablature / Markings Font:"),
        tab_line: OCT_LINES.iter().position(|l| *l == v.get("Score / Tablature / Markings Line:")).unwrap_or(1),
        strum: [STRUM_STYLES.iter().position(|l| *l == v.get("Score / Tablature / Up Strum Style:")).unwrap_or(0), STRUM_STYLES.iter().position(|l| *l == v.get("Score / Tablature / Down Strum Style:")).unwrap_or(0)],
    }
}

thread_local! {
    static EXT: RefCell<Ext> = RefCell::new(ext(&Values::default()));
}

/// The project's values for this frame's drawing.
pub fn set_ext(v: &Values) {
    let e = ext(v);
    EXT.with(|c| {
        if *c.borrow() != e {
            *c.borrow_mut() = e;
        }
    });
}

pub fn with<R>(f: impl FnOnce(&Ext) -> R) -> R {
    EXT.with(|c| f(&c.borrow()))
}

/// A font by the Choose menu's family at `size`.
pub fn font_for(family: &str, size: f32) -> egui::FontId {
    match family {
        "Monospace" => egui::FontId::monospace(size),
        "Bravura" => crate::look::music(size),
        _ => crate::look::regular(size),
    }
}

/// The chord grid's name font (Chords & Grids ▸ Grid Font); Sfera bold as before.
pub fn grid_name_font(size: f32) -> egui::FontId {
    with(|e| match e.grid_font.as_str() {
        "Monospace" | "Bravura" => font_for(&e.grid_font, size),
        _ => crate::look::bold(size),
    })
}

/// A clef's octave symbol text: `octave` +1 / −1 (8), +2 / −2 (15), none for 0.
pub fn octave_text(octave: i8) -> String {
    let i = match octave {
        1 => 0,
        -1 => 1,
        2 => 3,
        -2 => 4,
        _ => return String::new(),
    };
    with(|e| e.oct_text[i].clone())
}

/// A dashed / dotted / solid line.
fn styled_line(p: &egui::Painter, style: usize, x0: f32, x1: f32, y: f32, w: f32) {
    let st = egui::Stroke::new(w, egui::Color32::from_rgb(0x10, 0x10, 0x10));
    let mut cx = x0;
    match style {
        1 => {
            while cx < x1 {
                p.hline(cx..=(cx + 4.0).min(x1), y, st);
                cx += 7.0;
            }
        }
        2 => {
            while cx < x1 {
                p.circle_filled(egui::pos2(cx, y), w * 0.7, st.color);
                cx += 4.0;
            }
        }
        _ => {
            p.hline(x0..=x1, y, st);
        }
    }
}

/// A Tablature Markings symbol (`s.text`: su, sd, pm, lr, slap) above the staff at `x`; palm
/// mute and let ring run a line to `x2`. Names, sizes, font and line come from the project's
/// Tablature settings; the strums are arrows, lines or brackets by their style.
pub fn tab_marking(p: &egui::Painter, s: &lg_core::score::Symbol, x: f32, x2: f32, top: f32, sp: f32) -> egui::Rect {
    let ink = egui::Color32::from_rgb(0x10, 0x10, 0x10);
    let (names, sizes, font, line, strum) = with(|e| (e.tab_names.clone(), e.tab_sizes, e.tab_font.clone(), e.tab_line, e.strum));
    let y = top - 1.6 * sp;
    match s.text.as_str() {
        k @ ("su" | "sd") => {
            let up = k == "su";
            let style = strum[if up { 0 } else { 1 }];
            let (y0, y1) = (top - 0.5 * sp, top + 4.5 * sp);
            let (a, b) = if up { (y1, y0) } else { (y0, y1) };
            let st = egui::Stroke::new(1.2, ink);
            let cx = x + 0.6 * sp;
            match style {
                1 => {
                    p.vline(cx, y0..=y1, st);
                }
                2 => {
                    p.vline(cx, y0..=y1, st);
                    p.hline(cx - 0.5 * sp..=cx + 0.5 * sp, y0, st);
                    p.hline(cx - 0.5 * sp..=cx + 0.5 * sp, y1, st);
                }
                _ => {
                    p.vline(cx, y0..=y1, st);
                    let d = if up { 1.0 } else { -1.0 };
                    p.line_segment([egui::pos2(cx, b), egui::pos2(cx - 0.45 * sp, b + d * 0.9 * sp)], st);
                    p.line_segment([egui::pos2(cx, b), egui::pos2(cx + 0.45 * sp, b + d * 0.9 * sp)], st);
                    let _ = a;
                }
            }
            egui::Rect::from_min_max(egui::pos2(cx - 0.8 * sp, y0), egui::pos2(cx + 0.8 * sp, y1))
        }
        // tablature connections between two fret numbers: a tie, a slide, a bend, a hammer-on
        // (H) and a pull-off (P) from `x` to `x2`
        k @ ("tie" | "slide" | "bend" | "ho" | "po") => {
            let x2 = x2.max(x + 3.0 * sp);
            let st = egui::Stroke::new(1.2, ink);
            let y = top - 1.2 * sp;
            match k {
                "slide" => {
                    p.line_segment([egui::pos2(x, y + 0.6 * sp), egui::pos2(x2, y - 0.6 * sp)], st);
                }
                "bend" => {
                    // a curve up to an arrow head
                    let pts = crate::score::bezier([egui::pos2(x, y + 0.8 * sp), egui::pos2(x + (x2 - x) * 0.6, y + 0.8 * sp), egui::pos2(x2, y + 0.3 * sp), egui::pos2(x2, y - 0.9 * sp)], 16);
                    p.add(egui::Shape::line(pts, st));
                    p.line_segment([egui::pos2(x2, y - 0.9 * sp), egui::pos2(x2 - 0.4 * sp, y - 0.2 * sp)], st);
                    p.line_segment([egui::pos2(x2, y - 0.9 * sp), egui::pos2(x2 + 0.4 * sp, y - 0.2 * sp)], st);
                }
                _ => {
                    crate::score::curve(p, egui::pos2(x, y), egui::pos2(x2, y), -0.9 * sp, sp, ink, 1.0, 0.5);
                    if k != "tie" {
                        let g = p.layout_no_wrap(if k == "ho" { "H" } else { "P" }.into(), egui::FontId::proportional(sp * 1.2), ink);
                        p.galley(egui::pos2((x + x2) / 2.0 - g.size().x / 2.0, y - 2.4 * sp), g, ink);
                    }
                }
            }
            egui::Rect::from_min_max(egui::pos2(x, y - 2.4 * sp), egui::pos2(x2, y + 1.0 * sp))
        }
        k => {
            let i = match k {
                "pm" => 0,
                "lr" => 1,
                _ => 2,
            };
            // (the Guitar Markings text style: an edited family wins, its size scales)
            let (font, scale) = crate::scorelayout::style_family("Guitar Markings", &font);
            let g = p.layout_no_wrap(names[i].clone(), font_for(&font, scale * sizes[i] * sp / 7.0), ink);
            let r = egui::Rect::from_min_size(egui::pos2(x, y - g.size().y / 2.0), g.size());
            let w = g.size().x;
            p.galley(r.min, g, ink);
            if i < 2 && x2 > x + w + 4.0 {
                styled_line(p, line, x + w + 3.0, x2, y, 1.0);
                p.vline(x2, y..=y + 0.8 * sp, egui::Stroke::new(1.0, ink));
            }
            r.union(egui::Rect::from_min_max(r.min, egui::pos2(x2.max(r.max.x), r.max.y)))
        }
    }
}

/// Whether the Score may edit region (t, r): an alias or looped region only with Allow
/// alias/loop editing (Score ▸ Global); otherwise says so.
pub fn alias_blocked(app: &mut App, t: usize, r: usize) -> bool {
    let Some(rg) = app.project.as_ref().and_then(|p| p.tracks.get(t)?.regions.get(r)) else { return false };
    let blocked = (lg_core::regions::is_alias(rg) || rg.props.looped) && !with(|e| e.allow_alias);
    if blocked {
        app.tell("Alias and loop regions can't be edited in the Score (Project Settings ▸ Score ▸ Global ▸ Allow alias/loop editing)");
    }
    blocked
}

/// A region's score paper reaches the next region on the track when Fill gaps is on: where the
/// paper of the region starting at `start` ends (`end` otherwise), in ticks.
pub fn paper_end(starts: &[u32], start: u32, end: u32) -> u32 {
    if !with(|e| e.fill_gaps) {
        return end;
    }
    starts.iter().copied().filter(|&s| s >= end).min().unwrap_or(end).max(end).max(start)
}

fn check(ui: &mut egui::Ui, v: &mut Values, key: &str, label: &str) {
    let mut on = v.on(key);
    if ui.checkbox(&mut on, label).changed() {
        set(v, key, if on { "1" } else { "0" });
    }
}

fn popup(ui: &mut egui::Ui, v: &mut Values, key: &str, label: &str, choices: &[&str]) {
    ui.label(label);
    let cur = v.get(key);
    egui::ComboBox::from_id_salt(key).selected_text(&cur).width(180.0).show_ui(ui, |ui| {
        for c in choices {
            if ui.selectable_label(cur == *c, *c).clicked() {
                set(v, key, c);
            }
        }
    });
}

fn number(ui: &mut egui::Ui, v: &mut Values, key: &str, label: &str, hi: f32) {
    ui.label(label);
    let mut x = v.num(key);
    if ui.add(egui::DragValue::new(&mut x).range(0.0..=hi).speed(0.05).fixed_decimals(1)).changed() {
        set(v, key, &format!("{x:.1}"));
    }
}

/// Each sub-pane's extra fields (scoreset::pane calls this after its own).
pub fn pane(ui: &mut egui::Ui, v: &mut Values, sub: &str) {
    match sub {
        "Global" => {
            ui.separator();
            egui::Grid::new("sc-global-ext").num_columns(2).spacing([10.0, 5.0]).show(ui, |ui| {
                number(ui, v, &format!("{G}Slash Spacing:"), "Slash Spacing:", 20.0);
                ui.end_row();
                popup(ui, v, &format!("{G}Breve:"), "Breve:", &BREVES);
                ui.end_row();
            });
            ui.label(egui::RichText::new("Slash Spacing: staff spaces between beat slashes (0: at each beat).").small().color(crate::look::text_dim()));
            for (k, l) in [("Alternate repeat symbols", "Alternate repeat symbols"), ("Font-specific spacing and positioning", "Font-specific spacing and positioning"), ("Allow alias/loop editing", "Allow alias/loop editing"), ("Fill gaps", "Fill gaps")] {
                check(ui, v, &format!("{G}{k}"), l);
            }
        }
        "Clefs & Signatures" => {
            ui.separator();
            check(ui, v, &format!("{C}Show grace note accidentals"), "Show grace note accidentals");
            ui.label(egui::RichText::new("Time Signature").strong());
            check(ui, v, &format!("{C}Time Signature Display warnings at line breaks"), "Display warnings at line breaks");
            egui::Grid::new("sc-meter-size").num_columns(2).spacing([10.0, 5.0]).show(ui, |ui| {
                popup(ui, v, &format!("{C}Time Signature Size:"), "Size (single system):", &METER_SIZES);
                ui.end_row();
                popup(ui, v, &format!("{C}Time Signature Size (double system):"), "Size (double system):", &METER_SIZES);
                ui.end_row();
            });
            ui.label(egui::RichText::new("Octave Symbols").strong());
            ui.horizontal(|ui| {
                for (l, _) in OCT_FIELDS {
                    let k = format!("{C}Octave {l} text");
                    ui.label(l);
                    let mut t = v.get(&k);
                    if ui.add(egui::TextEdit::singleline(&mut t).desired_width(46.0)).changed() {
                        set(v, &k, &t);
                    }
                }
            });
            egui::Grid::new("sc-octave").num_columns(2).spacing([10.0, 5.0]).show(ui, |ui| {
                popup(ui, v, &format!("{C}Octave Font:"), "Font (Choose):", &FONTS);
                ui.end_row();
                popup(ui, v, &format!("{C}Octave Line:"), "Line:", &OCT_LINES);
                ui.end_row();
            });
            check(ui, v, &format!("{C}Octave Follow staff size"), "Follow staff size");
        }
        "Layout" => {
            ui.separator();
            egui::Grid::new("sc-layout-bars").num_columns(2).spacing([10.0, 5.0]).show(ui, |ui| {
                number(ui, v, &format!("{L}Bar Start Spacing:"), "Bar Start Spacing:", 30.0);
                ui.end_row();
                number(ui, v, &format!("{L}Bar End Spacing:"), "Bar End Spacing:", 30.0);
                ui.end_row();
            });
        }
        "Chords & Grids" => {
            ui.separator();
            egui::Grid::new("sc-grid-font").num_columns(2).spacing([10.0, 5.0]).show(ui, |ui| {
                popup(ui, v, &format!("{CG}Grid Font:"), "Grid Font:", &FONTS);
                ui.end_row();
            });
        }
        "Tablature" => {
            ui.separator();
            ui.label(egui::RichText::new("Tablature Markings").strong());
            egui::Grid::new("sc-tab-marks").num_columns(3).spacing([10.0, 5.0]).show(ui, |ui| {
                for n in TAB_NAMES {
                    ui.label(format!("{n}:"));
                    let k = format!("Score / Tablature / {n} text");
                    let mut t = v.get(&k);
                    if ui.add(egui::TextEdit::singleline(&mut t).desired_width(110.0)).changed() {
                        set(v, &k, &t);
                    }
                    number(ui, v, &format!("Score / Tablature / {n} size"), "Size:", 48.0);
                    ui.end_row();
                }
                popup(ui, v, "Score / Tablature / Markings Line:", "Line:", &OCT_LINES);
                ui.end_row();
                popup(ui, v, "Score / Tablature / Markings Font:", "Font (Choose):", &FONTS);
                ui.end_row();
                popup(ui, v, "Score / Tablature / Up Strum Style:", "Up Strum:", &STRUM_STYLES);
                ui.end_row();
                popup(ui, v, "Score / Tablature / Down Strum Style:", "Down Strum:", &STRUM_STYLES);
                ui.end_row();
            });
        }
        "MIDI Meaning" => crate::scoremeaning::pane(ui, v),
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_and_readback() {
        let mut v = Values::default();
        let e = ext(&v);
        assert_eq!((e.slash_spacing, e.alt_repeats, e.fill_gaps, e.breve, e.meter, e.bar_start), (0.0, false, false, 0, (1.0, 1.0), 0.0));
        assert_eq!(e.oct_text[0], "8");
        assert_eq!(e.oct_text[3], "15");
        set(&mut v, "Score / Global / Slash Spacing:", "4.5");
        set(&mut v, "Score / Global / Breve:", "Breve 3 (round)");
        set(&mut v, "Score / Clefs & Signatures / Octave +8 text", "8va");
        set(&mut v, "Score / Clefs & Signatures / Time Signature Size:", "150 %");
        set(&mut v, "Score / Layout / Bar End Spacing:", "2.0");
        let e = ext(&v);
        assert_eq!((e.slash_spacing, e.breve, e.oct_text[0].as_str(), e.meter.0, e.bar_end), (4.5, 3, "8va", 1.5, 2.0));
        assert_eq!(BREVES.len(), 5);
        assert_eq!(default_of("Score / Layout / Bar Start Spacing:").as_deref(), Some("0"));
    }

    #[test]
    fn tablature_markings_settings() {
        let mut v = Values::default();
        let e = ext(&v);
        assert_eq!((e.tab_names[0].as_str(), e.tab_line, e.strum), ("P.M.", 1, [0, 0]));
        set(&mut v, "Score / Tablature / Let Ring text", "L.R.");
        set(&mut v, "Score / Tablature / Markings Line:", "Dotted");
        set(&mut v, "Score / Tablature / Down Strum Style:", "Bracket");
        set(&mut v, "Score / Tablature / Slap size", "16");
        let e = ext(&v);
        assert_eq!((e.tab_names[1].as_str(), e.tab_line, e.strum[1], e.tab_sizes[2]), ("L.R.", 2, 2, 16.0));
        assert_eq!(TAB_PARTS.len(), 10);
        assert_eq!(crate::score::Part::GROUPS[14], TAB_PARTS.len());
        assert_eq!(crate::score::Part::from_index(14, 3), crate::score::Part::Tab(3));
    }

    #[test]
    fn fill_gaps_reaches_the_next_region() {
        let mut v = Values::default();
        set_ext(&v);
        assert_eq!(paper_end(&[0, 3840, 7680], 0, 1920), 1920);
        set(&mut v, "Score / Global / Fill gaps", "1");
        set_ext(&v);
        assert_eq!(paper_end(&[0, 3840, 7680], 0, 1920), 3840);
        assert_eq!(paper_end(&[0, 3840, 7680], 7680, 9000), 9000);
        set_ext(&Values::default());
    }
}
