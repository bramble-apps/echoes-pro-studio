//! Score project settings panes beyond scoreset.rs's: Tablature (twelve tuning sets and how
//! notes are given strings), Chords & Grids (chord symbol and chord grid look), Layout (line
//! thickness, slurs, ties, spacing of dots and accidentals, stem length; Defaults) and the
//! Global pane's spacing and beaming. The values live with the project's other settings
//! (projsettings.rs rows "Score / …"); `Opts` is what score.rs and scoregrid.rs draw by (set
//! once a frame with `set_opts`).

#[allow(unused_imports)]
use crate::menuscroll::{PopupFit as _, ResponseFit as _, UiFit as _};
use crate::projsettings::{set, Values};
use std::cell::RefCell;


/// Layout pane rows: (key label, shown label, default, range), grouped by heading.
pub const LAYOUT_ROWS: [(&str, &str, &str, f32, f32); 19] = [
    ("Staff Lines:", "Staff Lines:", "2", 0.0, 10.0),
    ("Stems:", "Stems:", "2", 0.0, 10.0),
    ("Ledger Lines:", "Ledger Lines:", "2", 0.0, 10.0),
    ("Bar Lines:", "Bar Lines:", "2", 0.0, 10.0),
    ("Tuplet Brackets:", "Tuplet Brackets:", "2", 0.0, 10.0),
    ("Hairpins:", "Hairpins:", "2", 0.0, 10.0),
    ("Slur Line Thickness:", "Line Thickness:", "3", 0.0, 10.0),
    ("Slur Horizontal Distance:", "Horizontal Distance:", "0", -20.0, 20.0),
    ("Slur Vertical Distance:", "Vertical Distance:", "0", -20.0, 20.0),
    ("Curve Height:", "Curve Height:", "0", -10.0, 10.0),
    ("Curvature:", "Curvature:", "0", -10.0, 10.0),
    ("Tie Line Thickness:", "Line Thickness:", "3", 0.0, 10.0),
    ("Horizontal Tie Position:", "Horizontal Position:", "0", -20.0, 20.0),
    ("Vertical Tie Position:", "Vertical Position:", "0", -20.0, 20.0),
    ("Dot to Note Distance:", "Dot to Note Distance:", "5", 0.0, 20.0),
    ("Dot to Dot Distance:", "Dot to Dot Distance:", "6", 2.0, 20.0),
    ("Accidental to Note Distance:", "Accidental to Note Distance:", "9", 4.0, 30.0),
    ("Accidental to Accidental Distance:", "Accidental to Accidental Distance:", "11", 4.0, 30.0),
    ("Stem Length:", "Stem Length:", "7", 3.0, 14.0),
];
const LAYOUT_HEADS: [(usize, &str); 4] = [(0, "Line Thickness"), (6, "Slurs"), (11, "Ties"), (14, "Spacing")];

pub const ASSIGN: [&str; 5] = ["Pitch", "Channel", "Inv. Channel", "Inv. Ch-1", "Inv. Ch-2"];
pub const HEAD_STYLES: [&str; 4] = ["Numbers only", "Numbers in circle", "Circle 1/1 1/2 notes only", "Black and white circles"];
pub const LANGUAGES: [&str; 4] = ["English", "German", "Romance", "Scandinavian"];
pub const ALIGN: [&str; 3] = ["Left", "Center", "Right"];
pub const SLASH_POS: [&str; 2] = ["Right", "Below"];
pub const MIN_FRETS: [&str; 3] = ["4", "5", "6"];
pub const SLUR_DIRS: [&str; 3] = ["Auto", "Above", "Below"];
pub const SIZES: [&str; 3] = ["Reduced", "Normal", "Enlarged"];

/// Logic's twelve default tuning sets: standard guitar first, common guitar tunings, then five
/// bass tunings (name | strings | assign | open string pitches from the lowest).
pub const TUNINGS: [&str; 12] = [
    "Guitar|6|Pitch|40,45,50,55,59,64",
    "Drop D|6|Pitch|38,45,50,55,59,64",
    "Open G|6|Pitch|38,43,50,55,59,62",
    "Open D|6|Pitch|38,45,50,54,57,62",
    "DADGAD|6|Pitch|38,45,50,55,57,62",
    "Open E|6|Pitch|40,47,52,56,59,64",
    "7-String Guitar|7|Pitch|35,40,45,50,55,59,64",
    "Bass|4|Pitch|28,33,38,43",
    "5-String Bass|5|Pitch|23,28,33,38,43",
    "6-String Bass|6|Pitch|23,28,33,38,43,48",
    "Drop D Bass|4|Pitch|26,33,38,43",
    "5-String Bass High C|5|Pitch|28,33,38,43,48",
];

/// One tuning set.
#[derive(Clone, Debug, PartialEq)]
pub struct Tuning {
    pub name: String,
    pub assign: usize,
    /// Open string pitches from the lowest string (3–16 of them).
    pub pitches: Vec<u8>,
}

impl Tuning {
    pub fn parse(s: &str) -> Tuning {
        let mut it = s.split('|');
        let name = it.next().unwrap_or("").to_string();
        let n: usize = it.next().and_then(|x| x.parse().ok()).unwrap_or(6).clamp(3, 16);
        let assign = ASSIGN.iter().position(|a| Some(*a) == it.next()).unwrap_or(0);
        let mut pitches: Vec<u8> = it.next().unwrap_or("").split(',').filter_map(|x| x.trim().parse().ok()).collect();
        // (more strings: each a fourth above the last; fewer: the lowest kept)
        while pitches.len() < n {
            let next = pitches.last().map_or(40, |p| p.saturating_add(5).min(127));
            pitches.push(next);
        }
        pitches.truncate(n);
        Tuning { name, assign, pitches }
    }

    pub fn text(&self) -> String {
        format!("{}|{}|{}|{}", self.name, self.pitches.len(), ASSIGN[self.assign.min(4)], self.pitches.iter().map(|p| p.to_string()).collect::<Vec<_>>().join(","))
    }

    /// Where a note goes: (string from the lowest, 0-based; fret). The MIDI channel (1–16)
    /// picks the string in the channel modes, the lowest allowed fret in Pitch mode.
    pub fn place(&self, pitch: u8, channel: u8) -> (usize, u8) {
        let n = self.pitches.len();
        let ch = channel.clamp(1, 16) as usize;
        let fret_on = |s: usize| (pitch as i32 - self.pitches[s] as i32).max(0) as u8;
        match self.assign {
            0 => {
                // the lowest playable fret, not below the channel's (channel 1: open strings too)
                let min = if ch <= 1 { 0 } else { ch as i32 };
                let best = (0..n).filter(|&s| pitch as i32 - self.pitches[s] as i32 >= min).min_by_key(|&s| (pitch as i32 - self.pitches[s] as i32, s));
                match best {
                    Some(s) => (s, fret_on(s)),
                    // (too low for every string: the lowest string)
                    None => (0, fret_on(0)),
                }
            }
            1 => {
                // channel = string from the lowest; 7–16 the highest
                let s = if ch >= 7 { n - 1 } else { (ch - 1).min(n - 1) };
                (s, fret_on(s))
            }
            k => {
                // from the highest (1) to the lowest (6 and above); Inv. Ch-1 / -2 one or two less
                let c = (ch as i32 - (k as i32 - 2)).max(1) as usize;
                let from_top = (c - 1).min(n - 1);
                let s = n - 1 - from_top;
                (s, fret_on(s))
            }
        }
    }
}

pub fn tuning(v: &Values, k: usize) -> Tuning {
    let key = format!("Score / Tablature / Set {}", k + 1);
    let t = v.get(&key);
    Tuning::parse(if t.is_empty() { TUNINGS[k.min(11)] } else { &t })
}

/// The tuning set a staff's clef stands for: "TAB 1" … "TAB 12"; TAB Guitar the first set,
/// TAB Bass the first bass set.
pub fn tab_set(clef: &str) -> Option<usize> {
    match clef {
        "TAB Guitar" => Some(0),
        "TAB Bass" => Some(7),
        c => c.strip_prefix("TAB ").and_then(|n| n.parse::<usize>().ok()).filter(|n| (1..=12).contains(n)).map(|n| n - 1),
    }
}

/// What the drawing code reads.
#[derive(Clone, Debug, PartialEq)]
pub struct Opts {
    // Layout: stroke factors (1 = the default)
    pub staff: f32,
    pub stem: f32,
    pub ledger: f32,
    pub bar: f32,
    pub tuplet: f32,
    pub hairpin: f32,
    pub slur: f32,
    /// Slurs: ends further apart / away from the notes (staff spaces), bow and roundness factors.
    pub slur_dx: f32,
    pub slur_dy: f32,
    pub slur_height: f32,
    pub slur_round: f32,
    /// Automatic slurs' default direction: 0 auto, 1 above, −1 below.
    pub slur_dir: i8,
    pub tie: f32,
    pub tie_dx: f32,
    pub tie_dy: f32,
    /// Staff spaces.
    pub dot_note: f32,
    pub dot_dot: f32,
    pub acc_note: f32,
    pub acc_acc: f32,
    pub stem_len: f32,
    // Global
    pub constant: f32,
    pub proportional: f32,
    pub slant: f32,
    pub min_slant: i32,
    pub max_slant: f32,
    // Chords & Grids
    pub chord_follow: bool,
    pub slash_below: bool,
    pub acc_scale: f32,
    pub language: usize,
    pub chord_align: usize,
    pub grid_scale: [f32; 3],
    pub chord_scale: [f32; 3],
    pub fingering: [bool; 3],
    pub min_frets: u8,
    pub barre_tie: bool,
    pub thumb_t: bool,
    pub left_handed: bool,
    // Tablature
    pub tunings: Vec<Tuning>,
    pub head_style: usize,
    pub thick_bass: bool,
    // Clefs & Signatures
    pub auto_key: bool,
    pub minimize: bool,
    pub naturals: bool,
    pub warn_clef: bool,
    pub warn_key: bool,
    /// Global ▸ Default Pedal Position: how far below the staff recorded sustain pedal markings
    /// sit (half staff spaces); 0 hides them.
    pub pedal_pos: f32,
}

impl Default for Opts {
    fn default() -> Opts {
        opts(&Values::default())
    }
}

fn g(v: &Values, sub: &str, l: &str) -> String {
    v.get(&format!("Score / {sub} / {l}"))
}

pub fn opts(v: &Values) -> Opts {
    let n = |sub: &str, l: &str| g(v, sub, l).parse::<f32>().unwrap_or(0.0);
    let on = |sub: &str, l: &str| g(v, sub, l) == "1";
    let la = "Layout";
    let f2 = |l: &str| n(la, l) / 2.0;
    let f3 = |l: &str| n(la, l) / 3.0;
    let tenth = |l: &str| n(la, l) * 0.1;
    let cg = "Chords & Grids";
    let pct = |l: &str| n(cg, l) / 100.0;
    let tb = "Tablature";
    Opts {
        staff: f2("Staff Lines:"),
        stem: f2("Stems:"),
        ledger: f2("Ledger Lines:"),
        bar: f2("Bar Lines:"),
        tuplet: f2("Tuplet Brackets:"),
        hairpin: f2("Hairpins:"),
        slur: f3("Slur Line Thickness:"),
        slur_dx: tenth("Slur Horizontal Distance:"),
        slur_dy: tenth("Slur Vertical Distance:"),
        slur_height: 1.0 + tenth("Curve Height:"),
        slur_round: tenth("Curvature:"),
        slur_dir: match g(v, "Layout", "Automatic Slur Direction:").as_str() {
            "Above" => 1,
            "Below" => -1,
            _ => 0,
        },
        tie: f3("Tie Line Thickness:"),
        tie_dx: tenth("Horizontal Tie Position:"),
        tie_dy: tenth("Vertical Tie Position:"),
        dot_note: tenth("Dot to Note Distance:"),
        dot_dot: tenth("Dot to Dot Distance:"),
        acc_note: tenth("Accidental to Note Distance:"),
        acc_acc: tenth("Accidental to Accidental Distance:"),
        stem_len: n(la, "Stem Length:") / 2.0,
        constant: n("Global", "Constant Spacing:") / 100.0,
        proportional: n("Global", "Proportional Spacing:") / 100.0,
        slant: n("Global", "Beaming Slant Factor:") / 100.0,
        min_slant: n("Global", "Minimum Slant:") as i32,
        max_slant: n("Global", "Maximum Slant:") / 100.0,
        chord_follow: on(cg, "Follow staff size"),
        slash_below: g(v, cg, "Slash Note Position:") == "Below",
        acc_scale: 1.0 + n(cg, "Accidental Scale:") * 0.1,
        language: LANGUAGES.iter().position(|x| *x == g(v, cg, "Language:")).unwrap_or(0),
        chord_align: ALIGN.iter().position(|x| *x == g(v, cg, "Alignment:")).unwrap_or(0),
        grid_scale: [pct("Grid Reduced:"), pct("Grid Normal:"), pct("Grid Enlarged:")],
        chord_scale: [pct("Chord Reduced:"), pct("Chord Normal:"), pct("Chord Enlarged:")],
        fingering: [on(cg, "Show Fingering Reduced"), on(cg, "Show Fingering Normal"), on(cg, "Show Fingering Enlarged")],
        min_frets: g(v, cg, "Minimum Number of Frets:").parse().unwrap_or(5),
        barre_tie: g(v, cg, "Barre:") == "Tie",
        thumb_t: g(v, cg, "Thumb:") != "5",
        left_handed: on(cg, "Left-Handed"),
        tunings: (0..12).map(|k| tuning(v, k)).collect(),
        head_style: HEAD_STYLES.iter().position(|x| *x == g(v, tb, "Head Style:")).unwrap_or(0),
        thick_bass: g(v, tb, "Bass String:") == "Thicker",
        auto_key: on("Clefs & Signatures", "Automatic key transposition"),
        minimize: on("Clefs & Signatures", "Minimize transposed accidentals"),
        naturals: on("Clefs & Signatures", "Show naturals"),
        warn_clef: on("Clefs & Signatures", "Clef Display warnings at line breaks"),
        warn_key: on("Clefs & Signatures", "Key Display warnings at line breaks"),
        pedal_pos: n("Global", "Default Pedal Position:"),
    }
}

thread_local! {
    static OPTS: RefCell<Opts> = RefCell::new(Opts::default());
}

/// The project's values for this frame's drawing.
pub fn set_opts(v: &Values) {
    crate::scoreext::set_ext(v);
    let o = opts(v);
    OPTS.with(|c| {
        if *c.borrow() != o {
            *c.borrow_mut() = o;
        }
    });
}

pub fn with<R>(f: impl FnOnce(&Opts) -> R) -> R {
    OPTS.with(|c| f(&c.borrow()))
}

/// The key a transposing staff style writes in (Clefs & Signatures): Automatic key
/// transposition off leaves it in C (every accidental on the notes); otherwise the concert key
/// moved by the transposition, never more than seven sharps or flats, and with Minimize
/// transposed accidentals the enharmonic key with fewer (D♭ major rather than C♯ major).
pub fn written_key(style: lg_notation::StaffStyle, key: lg_notation::Key) -> lg_notation::Key {
    if style.transpose == 0 || style.clefs.first() == Some(&lg_notation::Clef::Percussion) {
        return key;
    }
    let (auto, minimize) = with(|o| (o.auto_key, o.minimize));
    if !auto {
        return lg_notation::Key::default();
    }
    lg_notation::Key { fifths: transposed_fifths(key.fifths, style.transpose, minimize) }
}

pub fn transposed_fifths(fifths: i8, transpose: i8, minimize: bool) -> i8 {
    let mut f = fifths as i32 + 7 * transpose as i32;
    while f > 7 {
        f -= 12;
    }
    while f < -7 {
        f += 12;
    }
    if minimize {
        if f > 6 {
            f -= 12;
        } else if f < -6 {
            f += 12;
        }
    }
    f as i8
}

/// The old key's signs a key change cancels with naturals (Show naturals): every sign of the
/// old signature the new one doesn't keep (all of them when sharps change to flats or back).
pub fn cancelled(old: lg_notation::Key, new: lg_notation::Key, clef: lg_notation::Clef) -> Vec<(i32, i8)> {
    let keep: Vec<(i32, i8)> = new.signature_positions(clef);
    old.signature_positions(clef).into_iter().filter(|(p, a)| !keep.iter().any(|(q, b)| q == p && a == b)).collect()
}

/// Clefs & Signatures' extra rows.
pub fn clefs_extra(ui: &mut egui::Ui, v: &mut Values) {
    let cs = "Clefs & Signatures";
    check(ui, v, cs, "Clef Display warnings at line breaks", "Clefs: Display warnings at line breaks");
    check(ui, v, cs, "Key Display warnings at line breaks", "Key Signatures: Display warnings at line breaks");
    check(ui, v, cs, "Automatic key transposition", "Automatic key transposition");
    check(ui, v, cs, "Minimize transposed accidentals", "Minimize transposed accidentals");
    check(ui, v, cs, "Show naturals", "Show naturals");
}

/// A beam's slope after Beaming Slant Factor, Minimum Slant (the smallest interval, in staff
/// steps, that slants it) and Maximum Slant.
pub fn beam_slope(raw: f32, interval_steps: i32, o: &Opts) -> f32 {
    if interval_steps.abs() < o.min_slant.max(0) {
        return 0.0;
    }
    (raw * o.slant).clamp(-o.max_slant, o.max_slant)
}

/// A bar's width: Constant Spacing scales the width its notes need, Proportional Spacing adds
/// width by the bar's duration (`beats` quarter notes: four staff spaces each at 100%).
pub fn bar_width(content: f32, beats: f32, sp: f32, o: &Opts) -> f32 {
    (content * o.constant + beats * 4.0 * sp * o.proportional).max(4.0 * sp)
}

/// A chord letter in the chosen language (German: B is H, B♭ is B; Romance: Do Re Mi; the
/// Scandinavian H as German without the B♭ rename).
pub fn chord_letter(name: &str, language: usize) -> String {
    let (letter, rest) = name.split_at(name.chars().next().map_or(0, |c| c.len_utf8()));
    match language {
        1 | 3 if letter == "B" => {
            if language == 1 && (rest.starts_with('b') || rest.starts_with('♭')) {
                format!("B{}", &rest[rest.chars().next().map_or(0, |c| c.len_utf8())..])
            } else {
                format!("H{rest}")
            }
        }
        2 => {
            let r = match letter {
                "C" => "Do",
                "D" => "Re",
                "E" => "Mi",
                "F" => "Fa",
                "G" => "Sol",
                "A" => "La",
                "B" => "Si",
                x => x,
            };
            format!("{r}{rest}")
        }
        _ => name.to_string(),
    }
}

/// A chord's root and slash bass in the chosen language (the root's letter, the bass after /).
pub fn chord_language(lower: &str, bass: &str, language: usize) -> (String, String) {
    if language == 0 {
        return (lower.to_string(), bass.to_string());
    }
    let low = if lower.chars().next().is_some_and(|c| c.is_ascii_uppercase()) { chord_letter(lower, language) } else { lower.to_string() };
    let b = bass.strip_prefix('/').map_or(bass.to_string(), |x| format!("/{}", chord_letter(x, language)));
    (low, b)
}

// ---- fonts: the Choose buttons edit the text style each element uses ------------------------

/// The text styles a sub-pane's Choose buttons set: (label, style).
pub fn font_rows(sub: &str) -> &'static [(&'static str, &'static str)] {
    match sub {
        "Numbers & Names" => &[("Page Numbers Font:", "Page Numbers"), ("Bar Numbers Font:", "Bar Numbers"), ("Instrument Names Font:", "Instrument Names")],
        "Chords & Grids" => &[("Root Font:", "Chord Root"), ("Extension Font:", "Chord Extension")],
        "Tablature" => &[("Tablature Font:", "Tablature")],
        _ => &[],
    }
}

/// A font field ("Sfera 12 pt Bold") and its Choose… button, for each of the sub-pane's styles.
pub fn fonts(app: &mut crate::app::App, ui: &mut egui::Ui, sub: &str) {
    let rows = font_rows(sub);
    if rows.is_empty() {
        return;
    }
    let styles = app.project.as_ref().map(|p| p.score.styles()).unwrap_or_default();
    egui::Grid::new(("sc-fonts", sub)).num_columns(3).spacing([10.0, 4.0]).show(ui, |ui| {
        for (label, name) in rows {
            let Some(st) = styles.iter().find(|s| s.name == *name).cloned() else { continue };
            ui.label(*label);
            let fam = if st.family.is_empty() { "Sfera" } else { st.family.as_str() };
            let desc = format!("{fam} {:.0} pt{}{}", st.size, if st.bold { " Bold" } else { "" }, if st.italic { " Italic" } else { "" });
            ui.add(egui::Label::new(egui::RichText::new(desc).font(crate::score::style_font(&st, 7.0))));
            let mut s = st.clone();
            ui.menu_button_fit("Choose…", |ui| {
                ui.label(egui::RichText::new(*name).strong());
                egui::ComboBox::from_id_salt(("sc-font-fam", *name)).selected_text(fam).show_ui(ui, |ui| {
                    // (Studio's fonts, then every font installed on the computer: scorefonts.rs)
                    for f in crate::scorefonts::families() {
                        let shown = crate::scorefonts::shown(&f).to_string();
                        ui.selectable_value(&mut s.family, f, shown);
                    }
                });
                ui.add(egui::DragValue::new(&mut s.size).range(4.0..=96.0).speed(0.2).suffix(" pt"));
                ui.horizontal(|ui| {
                    ui.toggle_value(&mut s.bold, egui::RichText::new("B").strong());
                    ui.toggle_value(&mut s.italic, egui::RichText::new("I").italics());
                });
            });
            if s != st {
                app.checkpoint("Text Style");
                if let Some(p) = app.project.as_mut() {
                    p.score.set_style(s);
                }
                app.after_edit();
            }
            ui.end_row();
        }
    });
}

thread_local! {
    /// The project's text styles for the score being drawn (set by the Score Editor each frame).
    static EL_STYLES: std::cell::RefCell<Vec<lg_core::score::TextStyle>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// Set the text styles the score's automatic elements are drawn in this frame.
pub fn set_styles(styles: &[lg_core::score::TextStyle]) {
    EL_STYLES.with(|s| *s.borrow_mut() = styles.to_vec());
}

/// The text style `name` (as edited in Text Styles, else Logic's default) for the element.
pub fn style_of(name: &str) -> Option<lg_core::score::TextStyle> {
    EL_STYLES.with(|s| s.borrow().iter().find(|x| x.name == name).cloned()).or_else(|| lg_core::score::TextStyle::default_named(name))
}

/// The font of the automatic element drawn in text style `name`, `base` being its size at the
/// style's default size: Tuplets, Note Heads, Fingerings, Guitar Grid Fingerings ...
pub fn styled(name: &str, base: f32) -> egui::FontId {
    let def = lg_core::score::TextStyle::default_named(name).map_or(12.0, |d| d.size);
    let styles = EL_STYLES.with(|s| s.borrow().clone());
    element_font(&styles, name, def, base)
}

/// (family, size scale) of style `name` for elements with their own font setting (Octave
/// Symbols, Guitar Markings): an edited style's family wins over `family`, its size scales.
pub fn style_family(name: &str, family: &str) -> (String, f32) {
    let def = lg_core::score::TextStyle::default_named(name).map_or(12.0, |d| d.size);
    match style_of(name) {
        Some(s) => (if s.family.is_empty() { family.to_string() } else { s.family.clone() }, s.size / def),
        None => (family.to_string(), 1.0),
    }
}

/// A text style's font at Studio's size for the element (`base`: the size the style's default
/// size is drawn at), so the defaults look as before and a chosen size scales from there.
pub fn element_font(styles: &[lg_core::score::TextStyle], name: &str, default_size: f32, base: f32) -> egui::FontId {
    let st = styles.iter().find(|s| s.name == name);
    match st {
        Some(s) => {
            let size = base * s.size / default_size;
            match (s.family.as_str(), s.bold) {
                ("Monospace", _) => egui::FontId::monospace(size),
                ("Bravura", _) => crate::look::music(size),
                (f, _) if crate::scorefonts::family(f).is_some() => egui::FontId::new(size, crate::scorefonts::family(f).unwrap()),
                (_, true) => crate::look::bold(size),
                _ => crate::look::regular(size),
            }
        }
        None => crate::look::regular(base),
    }
}

// ---- the panes -----------------------------------------------------------------------------

fn num(ui: &mut egui::Ui, v: &mut Values, sub: &str, key: &str, shown: &str, lo: f32, hi: f32, unit: &str) {
    let k = format!("Score / {sub} / {key}");
    ui.label(shown);
    let mut x = v.num(&k);
    if ui.add(egui::DragValue::new(&mut x).range(lo..=hi).speed(0.2).fixed_decimals(0).suffix(unit)).changed() {
        set(v, &k, &format!("{x:.0}"));
    }
}

fn check(ui: &mut egui::Ui, v: &mut Values, sub: &str, key: &str, shown: &str) {
    let k = format!("Score / {sub} / {key}");
    let mut on = v.on(&k);
    if ui.checkbox(&mut on, shown).changed() {
        set(v, &k, if on { "1" } else { "0" });
    }
}

fn popup(ui: &mut egui::Ui, v: &mut Values, sub: &str, key: &str, choices: &[&str]) {
    let k = format!("Score / {sub} / {key}");
    ui.label(key);
    let cur = v.get(&k);
    egui::ComboBox::from_id_salt(&k).selected_text(&cur).width(170.0).show_ui(ui, |ui| {
        for c in choices {
            if ui.selectable_label(cur == *c, *c).clicked() {
                set(v, &k, c);
            }
        }
    });
}

fn radio(ui: &mut egui::Ui, v: &mut Values, sub: &str, key: &str, choices: &[&str]) {
    let k = format!("Score / {sub} / {key}");
    ui.label(key);
    let cur = v.get(&k);
    ui.horizontal(|ui| {
        for c in choices {
            if ui.radio(cur == *c, *c).clicked() {
                set(v, &k, c);
            }
        }
    });
}

/// Global's extra rows (spacing and beaming).
pub fn global_extra(ui: &mut egui::Ui, v: &mut Values) {
    egui::Grid::new("sc-global-sp").num_columns(4).spacing([10.0, 5.0]).show(ui, |ui| {
        num(ui, v, "Global", "Constant Spacing:", "Constant Spacing:", 0.0, 200.0, " %");
        num(ui, v, "Global", "Proportional Spacing:", "Proportional Spacing:", 0.0, 200.0, " %");
        ui.end_row();
        num(ui, v, "Global", "Beaming Slant Factor:", "Beaming Slant Factor:", 0.0, 200.0, " %");
        num(ui, v, "Global", "Minimum Slant:", "Minimum Slant:", 0.0, 10.0, "");
        ui.end_row();
        num(ui, v, "Global", "Maximum Slant:", "Maximum Slant:", 0.0, 50.0, "");
        num(ui, v, "Global", "Default Pedal Position:", "Default Pedal Position:", 0.0, 40.0, "");
        ui.end_row();
    });
}

/// The panes this file adds; false for another sub-pane.
pub fn pane(ui: &mut egui::Ui, v: &mut Values, sub: &str) -> bool {
    match sub {
        "Layout" => {
            let la = "Layout";
            for (h, (start, title)) in LAYOUT_HEADS.iter().enumerate() {
                let end = LAYOUT_HEADS.get(h + 1).map_or(LAYOUT_ROWS.len(), |x| x.0);
                ui.label(egui::RichText::new(*title).strong());
                egui::Grid::new(("sc-layout", h)).num_columns(4).spacing([10.0, 4.0]).show(ui, |ui| {
                    for (i, (key, shown, _, lo, hi)) in LAYOUT_ROWS[*start..end].iter().enumerate() {
                        num(ui, v, la, key, shown, *lo, *hi, "");
                        if i % 2 == 1 {
                            ui.end_row();
                        }
                    }
                });
            }
            // (automatic slurs' direction where a note has none of its own)
            egui::Grid::new("sc-layout-slurdir").num_columns(2).spacing([10.0, 4.0]).show(ui, |ui| {
                popup(ui, v, la, "Automatic Slur Direction:", &SLUR_DIRS);
                ui.end_row();
            });
            if ui.button("Defaults").on_hover_text("Every Layout parameter back to its default").clicked() {
                for (key, _, d, _, _) in LAYOUT_ROWS {
                    set(v, &format!("Score / Layout / {key}"), d);
                }
                set(v, "Score / Layout / Automatic Slur Direction:", "Auto");
            }
            true
        }
        "Chords & Grids" => {
            let cg = "Chords & Grids";
            ui.label(egui::RichText::new("Chord").strong());
            egui::Grid::new("sc-chords").num_columns(4).spacing([10.0, 5.0]).show(ui, |ui| {
                popup(ui, v, cg, "Slash Note Position:", &SLASH_POS);
                num(ui, v, cg, "Accidental Scale:", "Accidental Scale:", -10.0, 10.0, "");
                ui.end_row();
                popup(ui, v, cg, "Language:", &LANGUAGES);
                popup(ui, v, cg, "Alignment:", &ALIGN);
                ui.end_row();
            });
            check(ui, v, cg, "Follow staff size", "Follow staff size");
            ui.separator();
            ui.label(egui::RichText::new("Grid").strong());
            egui::Grid::new("sc-grids").num_columns(4).spacing([10.0, 5.0]).show(ui, |ui| {
                ui.label("");
                for s in SIZES {
                    ui.label(s);
                }
                ui.end_row();
                for (row, pre) in [("Grid Scaling:", "Grid"), ("Chord Scaling:", "Chord")] {
                    ui.label(row);
                    for s in SIZES {
                        let k = format!("Score / {cg} / {pre} {s}:");
                        let mut x = v.num(&k);
                        if ui.add(egui::Slider::new(&mut x, 25.0..=250.0).suffix(" %").fixed_decimals(0)).changed() {
                            set(v, &k, &format!("{x:.0}"));
                        }
                    }
                    ui.end_row();
                }
                ui.label("Show Fingering:");
                for s in SIZES {
                    check(ui, v, cg, &format!("Show Fingering {s}"), "");
                }
                ui.end_row();
                popup(ui, v, cg, "Minimum Number of Frets:", &MIN_FRETS);
                ui.end_row();
                radio(ui, v, cg, "Barre:", &["Tie", "Block"]);
                ui.end_row();
                radio(ui, v, cg, "Thumb:", &["5", "T"]);
                ui.end_row();
            });
            check(ui, v, cg, "Left-Handed", "Left-Handed");
            true
        }
        "Tablature" => {
            tab_pane(ui, v);
            true
        }
        _ => false,
    }
}

fn note_name(p: u8) -> String {
    const N: [&str; 12] = ["C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B"];
    format!("{}{}", N[(p % 12) as usize], p as i32 / 12 - 2)
}

fn tab_pane(ui: &mut egui::Ui, v: &mut Values) {
    let tb = "Tablature";
    let first_id = egui::Id::new("tab-first-string");
    let first: usize = ui.ctx().data(|d| d.get_temp(first_id)).unwrap_or(0);
    let rename_id = egui::Id::new("tab-renaming");
    let renaming: Option<(usize, String)> = ui.ctx().data(|d| d.get_temp(rename_id));
    let mut new_first = first;
    let mut new_rename = renaming.clone();
    egui::Grid::new("sc-tab").num_columns(4).spacing([8.0, 3.0]).striped(true).show(ui, |ui| {
        ui.label("Name");
        ui.label("Strings");
        ui.label("Assign");
        ui.horizontal(|ui| {
            if ui.small_button("◀").clicked() {
                new_first = first.saturating_sub(1);
            }
            ui.label("String Pitch");
            if ui.small_button("▶").clicked() {
                new_first = (first + 1).min(8);
            }
        });
        ui.end_row();
        for k in 0..12 {
            let key = format!("Score / Tablature / Set {}", k + 1);
            let mut t = tuning(v, k);
            let before = t.clone();
            // (double-click the name to rename it)
            match &mut new_rename {
                Some((rk, text)) if *rk == k => {
                    let te = ui.add(egui::TextEdit::singleline(text).desired_width(120.0));
                    crate::widgets::focus_once(ui, &te);
                    if te.lost_focus() {
                        if !text.trim().is_empty() {
                            t.name = text.trim().replace('|', "");
                        }
                        new_rename = None;
                    }
                }
                _ => {
                    if ui.add(egui::Label::new(&t.name).sense(egui::Sense::click())).double_clicked() {
                        new_rename = Some((k, t.name.clone()));
                    }
                }
            }
            let mut n = t.pitches.len();
            egui::ComboBox::from_id_salt(("tab-strings", k)).selected_text(n.to_string()).width(44.0).show_ui(ui, |ui| {
                for c in 3..=16 {
                    ui.selectable_value(&mut n, c, c.to_string());
                }
            });
            if n != t.pitches.len() {
                t = Tuning::parse(&format!("{}|{}|{}|{}", t.name, n, ASSIGN[t.assign], t.pitches.iter().map(|p| p.to_string()).collect::<Vec<_>>().join(",")));
            }
            egui::ComboBox::from_id_salt(("tab-assign", k)).selected_text(ASSIGN[t.assign]).width(90.0).show_ui(ui, |ui| {
                for (i, a) in ASSIGN.iter().enumerate() {
                    ui.selectable_value(&mut t.assign, i, *a);
                }
            });
            // (up to eight string pitch fields at once; the arrows show the others)
            ui.horizontal(|ui| {
                let len = t.pitches.len();
                for s in first.min(len.saturating_sub(1))..(first + 8).min(len) {
                    let mut p = t.pitches[s] as i32;
                    let r = ui.add(egui::DragValue::new(&mut p).range(0..=127).speed(0.15).custom_formatter(|x, _| note_name(x as u8)).custom_parser(|s| parse_note(s).map(|x| x as f64)));
                    if r.changed() {
                        t.pitches[s] = p as u8;
                    }
                }
            });
            ui.end_row();
            if t != before {
                set(v, &key, &t.text());
            }
        }
    });
    ui.ctx().data_mut(|d| {
        d.insert_temp(first_id, new_first);
        match new_rename {
            Some(r) => {
                d.insert_temp(rename_id, r);
            }
            None => d.remove::<(usize, String)>(rename_id),
        }
    });
    ui.separator();
    egui::Grid::new("sc-tab2").num_columns(2).spacing([10.0, 5.0]).show(ui, |ui| {
        popup(ui, v, tb, "Head Style:", &HEAD_STYLES);
        ui.end_row();
        radio(ui, v, tb, "Bass String:", &["Same", "Thicker"]);
        ui.end_row();
    });
}

/// "E2", "F#3", "Bb1" → MIDI pitch (C3 = 60, as Logic).
pub fn parse_note(s: &str) -> Option<u8> {
    let s = s.trim();
    let mut ch = s.chars();
    let l = ch.next()?.to_ascii_uppercase();
    let base = match l {
        'C' => 0,
        'D' => 2,
        'E' => 4,
        'F' => 5,
        'G' => 7,
        'A' => 9,
        'B' => 11,
        _ => return s.parse().ok(),
    };
    let rest: String = ch.collect();
    let (alter, oct) = if let Some(r) = rest.strip_prefix('#') { (1, r) } else if let Some(r) = rest.strip_prefix('b') { (-1, r) } else { (0, rest.as_str()) };
    let o: i32 = oct.parse().ok()?;
    let p = (o + 2) * 12 + base + alter;
    (0..=127).contains(&p).then_some(p as u8)
}

#[cfg(test)]
mod tests {

    #[test]
    fn automatic_elements_follow_their_text_styles() {
        let mut st = lg_core::score::TextStyle::default_named("Tuplets").unwrap();
        set_styles(&[st.clone()]);
        let a = styled("Tuplets", 15.0);
        st.size = 20.0;
        st.family = "Monospace".into();
        set_styles(&[st]);
        let b = styled("Tuplets", 15.0);
        assert_eq!((a.size, b.size), (15.0, 30.0));
        assert_eq!(b.family, egui::FontFamily::Monospace);
        let mut g = lg_core::score::TextStyle::default_named("Guitar Markings").unwrap();
        assert_eq!(style_family("Guitar Markings", "Sfera"), ("Sfera".to_string(), 1.0));
        g.family = "Bravura".into();
        g.size = 5.0;
        set_styles(&[g]);
        assert_eq!(style_family("Guitar Markings", "Sfera"), ("Bravura".to_string(), 0.5));
        set_styles(&[]);
    }

    use super::*;

    #[test]
    fn tuning_sets_and_assign() {
        let v = Values::default();
        let t = tuning(&v, 0);
        assert_eq!(t.pitches, vec![40, 45, 50, 55, 59, 64]);
        assert_eq!(tuning(&v, 7).pitches.len(), 4);
        // Pitch: A3 (57) on channel 1 → G string fret 2; on channel 3 → D string fret 7
        assert_eq!(t.place(57, 1), (3, 2));
        assert_eq!(t.place(57, 3), (2, 7));
        // Channel: channel = string from the lowest; 7 and above the highest
        let mut c = t.clone();
        c.assign = 1;
        assert_eq!(c.place(57, 1), (0, 17));
        assert_eq!(c.place(64, 9), (5, 0));
        // Inv. Channel: 1 the highest string, 6 and above the lowest
        c.assign = 2;
        assert_eq!(c.place(64, 1).0, 5);
        assert_eq!(c.place(40, 6).0, 0);
        assert_eq!(c.place(40, 12).0, 0);
        // Inv. Ch-1 / Ch-2: the channel one or two less (channel 2 → highest string)
        c.assign = 3;
        assert_eq!(c.place(64, 2).0, 5);
        c.assign = 4;
        assert_eq!(c.place(64, 3).0, 5);
        // strings 3–16
        assert_eq!(Tuning::parse("X|2|Pitch|40").pitches.len(), 3);
        assert_eq!(Tuning::parse("X|20|Pitch|40").pitches.len(), 16);
        assert_eq!(Tuning::parse(&t.text()), t);
        assert_eq!(tab_set("TAB 3"), Some(2));
        assert_eq!(tab_set("TAB Bass"), Some(7));
        // (Logic's names: C3 = 60, so the guitar's low E, 40, is E1)
        assert_eq!(parse_note("E1"), Some(40));
        assert_eq!(parse_note("F#3"), Some(66));
        assert_eq!(note_name(40), "E1");
    }

    #[test]
    fn layout_beams_spacing_chords() {
        let mut v = Values::default();
        let o = opts(&v);
        assert_eq!((o.staff, o.stem, o.tie, o.stem_len, o.dot_note), (1.0, 1.0, 1.0, 3.5, 0.5));
        assert!((o.acc_note - 0.9).abs() < 1e-5 && (o.acc_acc - 1.1).abs() < 1e-5);
        assert_eq!(beam_slope(0.1, 3, &o), 0.1);
        assert_eq!(beam_slope(0.5, 3, &o), 0.18);
        set(&mut v, "Score / Global / Minimum Slant:", "4");
        set(&mut v, "Score / Global / Beaming Slant Factor:", "50");
        let o = opts(&v);
        assert_eq!(beam_slope(0.1, 3, &o), 0.0);
        assert_eq!(beam_slope(0.1, 4, &o), 0.05);
        // proportional only: every 4/4 bar the same width
        set(&mut v, "Score / Global / Constant Spacing:", "0");
        set(&mut v, "Score / Global / Proportional Spacing:", "100");
        let o = opts(&v);
        assert_eq!(bar_width(30.0, 4.0, 1.0, &o), bar_width(90.0, 4.0, 1.0, &o));
        assert_eq!(chord_language("Bb7", "/B", 1), ("B7".into(), "/H".into()));
        assert_eq!(chord_language("Cmaj", "/G", 2), ("Domaj".into(), "/Sol".into()));
        assert_eq!(chord_language("Am", "", 0), ("Am".into(), String::new()));
        // B major for a B♭ instrument: C♯ major, or D♭ major with Minimize; never past seven
        assert_eq!(transposed_fifths(5, 2, false), 7);
        assert_eq!(transposed_fifths(5, 2, true), -5);
        assert_eq!(transposed_fifths(6, 2, false), -4);
        // D major to F major: both sharps cancelled; A to D: G♯ only
        let k = |f: i8| lg_notation::Key { fifths: f };
        assert_eq!(cancelled(k(2), k(-1), lg_notation::Clef::Treble).len(), 2);
        assert_eq!(cancelled(k(3), k(2), lg_notation::Clef::Treble).len(), 1);
    }
}
