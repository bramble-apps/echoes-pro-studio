//! Alchemy's Preset browser, as Logic's: the presets that match the column choices and the search,
//! in columns left to right — Category, Subcategory, two attribute columns (a click on the header
//! chooses Articulation, Genre, Newer Than, Older Than, Sound Designer, Sound Library, Timbre or
//! User Tags), Rating and Preset with the count — each with All at the top, Command-click and
//! Shift-click for several entries; sorting by Preset or Rating (again: reversed; rated above
//! unrated, highest first); the search field (Enter or the magnifier; the clear button; terms
//! match names, attributes, comments, artist names and tags; a minus excludes; asterisks filter
//! by rating; the last search kept); Comments and User Tags of the loaded preset; the User Tags
//! menu (New Tag…, check / uncheck, Delete Tag From All Presets); Edit (preset edit mode: six
//! columns in an enlarged browser, assignments to every selected preset saved at once; Sound
//! Library fixed) and Close; star ratings 1–5 (unrated: three white stars; drag left off them to
//! remove a rating). The ratings, tags, comments and attributes live in
//! Alchemy_Preset_Ratings_And_Tags.db beside the user's presets; categories change only there.

#[allow(unused_imports)]
use crate::menuscroll::{PopupFit as _, ResponseFit as _, UiFit as _};
use std::collections::BTreeMap;
use std::sync::Mutex;

use egui::{pos2, vec2, Align2, Color32, Rect, Sense, Stroke};

use crate::alchemyrack::{BLUE, ORANGE};
use crate::look;
use crate::synthui::{rgb, Pane};

/// A widget at `r` without moving the parent's cursor (`Ui::put` would pull the plug-in
/// window's footer up to it).
pub fn put_at(ui: &mut egui::Ui, r: Rect, w: impl egui::Widget) -> egui::Response {
    ui.new_child(egui::UiBuilder::new().max_rect(r).layout(egui::Layout::left_to_right(egui::Align::Center))).add_sized(r.size(), w)
}

pub const DB_NAME: &str = "Alchemy_Preset_Ratings_And_Tags.db";
pub const CATEGORIES: &[&str] = &["Arpeggiated", "Bass", "Brass", "Drums", "FX", "Guitar", "Keys", "Lead", "Mallet", "Organ", "Pad", "Percussion", "Plucked", "Sequence", "Soundscape", "Strings", "Synth", "Vocal", "Woodwind"];
pub const SUBCATEGORIES: &[&str] = &["Analog", "Digital", "Acoustic", "Electric", "Evolving", "Hybrid", "Processed", "Rhythmic"];
pub const ATTRS: &[&str] = &["Articulation", "Genre", "Newer Than", "Older Than", "Sound Designer", "Sound Library", "Timbre", "User Tags"];
const ARTICULATIONS: &[&str] = &["Long", "Short", "Sustained", "Percussive", "Plucked", "Bowed", "Legato", "Staccato"];
const GENRES: &[&str] = &["Ambient", "Cinematic", "Electronic", "Hip Hop", "House", "Pop", "Rock", "Techno", "Trance", "World"];
const TIMBRES: &[&str] = &["Bright", "Dark", "Warm", "Cold", "Clean", "Dirty", "Hard", "Soft", "Thick", "Thin", "Wide"];
const AGES: &[(&str, u64)] = &[("1 Day", 86400), ("1 Week", 604800), ("1 Month", 2592000), ("3 Months", 7776000), ("1 Year", 31536000)];
pub const UNKNOWN_ARTIST: &str = "Unknown Artist";

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Meta {
    pub category: String,
    pub sub: String,
    /// 0: unrated, else 1–5 stars.
    pub rating: u8,
    pub comment: String,
    pub tags: Vec<String>,
    /// Articulation, Genre, Timbre values.
    pub attrs: BTreeMap<String, Vec<String>>,
    pub designer: String,
    pub library: String,
    /// The names typed for the Transform pad's snapshots (the Browser search finds them).
    pub snaps: Vec<String>,
    /// When it was saved (Unix seconds).
    pub added: u64,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Db {
    pub presets: BTreeMap<String, Meta>,
    pub tags: Vec<String>,
    pub search: String,
}

fn now() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

fn esc(s: &str) -> String {
    s.replace('\\', "\\\\").replace('\n', "\\n")
}

fn unesc(s: &str) -> String {
    let mut out = String::new();
    let mut it = s.chars();
    while let Some(c) = it.next() {
        if c == '\\' {
            match it.next() {
                Some('n') => out.push('\n'),
                Some(x) => out.push(x),
                None => {}
            }
        } else {
            out.push(c);
        }
    }
    out
}

impl Db {
    pub fn parse(text: &str) -> Db {
        let mut db = Db::default();
        let mut cur: Option<String> = None;
        for line in text.lines() {
            if let Some(n) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
                let n = unesc(n);
                db.presets.entry(n.clone()).or_default();
                cur = Some(n);
                continue;
            }
            let Some((k, v)) = line.split_once('=') else { continue };
            let v = unesc(v);
            let list = |v: &str| v.split('\u{1f}').filter(|x| !x.is_empty()).map(String::from).collect::<Vec<_>>();
            match &cur {
                None => match k {
                    "tags" => db.tags = list(&v),
                    "search" => db.search = v,
                    _ => {}
                },
                Some(n) => {
                    let m = db.presets.entry(n.clone()).or_default();
                    match k {
                        "category" => m.category = v,
                        "sub" => m.sub = v,
                        "rating" => m.rating = v.parse().unwrap_or(0).min(5),
                        "comment" => m.comment = v,
                        "tags" => m.tags = list(&v),
                        "designer" => m.designer = v,
                        "library" => m.library = v,
                        "snapshots" => m.snaps = list(&v),
                        "added" => m.added = v.parse().unwrap_or(0),
                        a => {
                            m.attrs.insert(a.to_string(), list(&v));
                        }
                    }
                }
            }
        }
        db
    }
    pub fn text(&self) -> String {
        let j = |v: &[String]| esc(&v.join("\u{1f}"));
        let mut s = format!("tags={}\nsearch={}\n", j(&self.tags), esc(&self.search));
        for (n, m) in &self.presets {
            s += &format!("[{}]\ncategory={}\nsub={}\nrating={}\ncomment={}\ntags={}\ndesigner={}\nlibrary={}\nadded={}\n", esc(n), esc(&m.category), esc(&m.sub), m.rating, esc(&m.comment), j(&m.tags), esc(&m.designer), esc(&m.library), m.added);
            if !m.snaps.is_empty() {
                s += &format!("snapshots={}\n", j(&m.snaps));
            }
            for (a, v) in &m.attrs {
                s += &format!("{a}={}\n", j(v));
            }
        }
        s
    }
    pub fn meta(&self, name: &str) -> Meta {
        self.presets.get(name).cloned().unwrap_or_else(|| Meta { designer: UNKNOWN_ARTIST.into(), library: "User".into(), ..Default::default() })
    }
    pub fn meta_mut(&mut self, name: &str) -> &mut Meta {
        self.presets.entry(name.to_string()).or_insert_with(|| Meta { designer: UNKNOWN_ARTIST.into(), library: "User".into(), ..Default::default() })
    }
    /// A preset saved now: the category and attributes of the one it came from, the Artist Name
    /// (else Unknown Artist), the user's library.
    pub fn saved(&mut self, name: &str, from: Option<&str>, artist: &str) {
        let mut m = from.map(|f| self.meta(f)).unwrap_or_default();
        m.designer = if artist.trim().is_empty() { UNKNOWN_ARTIST.into() } else { artist.trim().into() };
        m.library = "User".into();
        m.added = now();
        m.rating = 0;
        m.comment.clear();
        self.presets.insert(name.to_string(), m);
    }
    pub fn toggle_tag(&mut self, name: &str, tag: &str) {
        let m = self.meta_mut(name);
        if let Some(i) = m.tags.iter().position(|t| t == tag) {
            m.tags.remove(i);
        } else {
            m.tags.push(tag.to_string());
        }
    }
    pub fn new_tag(&mut self, names: &[String], tag: &str) {
        let tag = tag.trim();
        if tag.is_empty() {
            return;
        }
        if !self.tags.iter().any(|t| t == tag) {
            self.tags.push(tag.to_string());
            self.tags.sort();
        }
        for n in names {
            let m = self.meta_mut(n);
            if !m.tags.iter().any(|t| t == tag) {
                m.tags.push(tag.to_string());
            }
        }
    }
    pub fn delete_tag(&mut self, tag: &str) {
        self.tags.retain(|t| t != tag);
        for m in self.presets.values_mut() {
            m.tags.retain(|t| t != tag);
        }
    }
}

/// The values a column (Category, Subcategory or an attribute) lists.
pub fn values(db: &Db, col: &str, names: &[String], cats: &[String]) -> Vec<String> {
    let fixed: &[&str] = match col {
        "Category" => CATEGORIES,
        "Articulation" => ARTICULATIONS,
        "Genre" => GENRES,
        "Timbre" => TIMBRES,
        "Newer Than" | "Older Than" => &[],
        _ => &[],
    };
    let mut v: Vec<String> = fixed.iter().map(|s| s.to_string()).collect();
    match col {
        "Newer Than" | "Older Than" => v = AGES.iter().map(|a| a.0.to_string()).collect(),
        "Subcategory" => {
            v = SUBCATEGORIES.iter().map(|s| s.to_string()).collect();
            for n in names {
                let m = db.meta(n);
                if !m.sub.is_empty() && (cats.is_empty() || cats.contains(&m.category)) && !v.contains(&m.sub) {
                    v.push(m.sub);
                }
            }
        }
        "Sound Designer" => {
            for n in names {
                let d = db.meta(n).designer;
                if !v.contains(&d) {
                    v.push(d);
                }
            }
            v.sort();
        }
        "Sound Library" => {
            for n in names {
                let d = db.meta(n).library;
                if !v.contains(&d) {
                    v.push(d);
                }
            }
        }
        "User Tags" => v = db.tags.clone(),
        _ => {}
    }
    v
}

/// Whether preset `name` has `value` in column `col`.
pub fn has(db: &Db, name: &str, col: &str, value: &str) -> bool {
    let m = db.meta(name);
    match col {
        "Category" => m.category == value,
        "Subcategory" => m.sub == value,
        "Sound Designer" => m.designer == value,
        "Sound Library" => m.library == value,
        "User Tags" => m.tags.iter().any(|t| t == value),
        "Newer Than" | "Older Than" => {
            let age = AGES.iter().find(|a| a.0 == value).map(|a| a.1).unwrap_or(0);
            let since = now().saturating_sub(m.added);
            if col == "Newer Than" { since <= age } else { since > age }
        }
        a => m.attrs.get(a).is_some_and(|v| v.iter().any(|x| x == value)),
    }
}

/// The search terms: included words, excluded (a minus before them) and the star count
/// (asterisks).
pub fn parse_search(q: &str) -> (Vec<String>, Vec<String>, Option<u8>) {
    let (mut inc, mut exc, mut stars) = (Vec::new(), Vec::new(), None);
    for w in q.split_whitespace() {
        if !w.is_empty() && w.chars().all(|c| c == '*') {
            stars = Some(w.len().min(5) as u8);
        } else if let Some(x) = w.strip_prefix('-') {
            if !x.is_empty() {
                exc.push(x.to_lowercase());
            }
        } else {
            inc.push(w.to_lowercase());
        }
    }
    (inc, exc, stars)
}

fn matches(db: &Db, name: &str, term: &str) -> bool {
    let m = db.meta(name);
    let hit = |s: &str| s.to_lowercase().contains(term);
    hit(name) || hit(&m.category) || hit(&m.sub) || hit(&m.comment) || hit(&m.designer) || m.snaps.iter().any(|t| hit(t)) || m.tags.iter().any(|t| hit(t)) || m.attrs.values().flatten().any(|v| hit(v))
}

/// The browser's choices: the column selections (empty: All), the two attribute columns, the
/// search applied and the sort.
#[derive(Clone, Debug, Default)]
pub struct Query {
    pub cat: Vec<String>,
    pub sub: Vec<String>,
    pub attr: [usize; 2],
    pub attr_sel: [Vec<String>; 2],
    pub search: String,
    /// Sort by rating (else name); reversed.
    pub by_rating: bool,
    pub reverse: bool,
}

impl Query {
    pub fn new() -> Query {
        Query { attr: [6, 1], ..Default::default() }
    }
}

/// The presets matching the query, sorted.
pub fn list(db: &Db, names: &[String], q: &Query) -> Vec<String> {
    let (inc, exc, stars) = parse_search(&q.search);
    let col_ok = |n: &str, col: &str, sel: &[String]| sel.is_empty() || sel.iter().any(|v| has(db, n, col, v));
    let mut v: Vec<String> = names
        .iter()
        .filter(|n| col_ok(n, "Category", &q.cat) && col_ok(n, "Subcategory", &q.sub))
        .filter(|n| (0..2).all(|k| col_ok(n, ATTRS[q.attr[k].min(ATTRS.len() - 1)], &q.attr_sel[k])))
        .filter(|n| inc.iter().all(|t| matches(db, n, t)) && !exc.iter().any(|t| matches(db, n, t)))
        .filter(|n| stars.is_none_or(|s| db.meta(n).rating == s))
        .cloned()
        .collect();
    if q.by_rating {
        // rated above unrated, highest first; names break ties
        v.sort_by(|a, b| {
            let (ra, rb) = (db.meta(a).rating, db.meta(b).rating);
            rb.cmp(&ra).then_with(|| a.to_lowercase().cmp(&b.to_lowercase()))
        });
    } else {
        v.sort_by_key(|a| a.to_lowercase());
    }
    if q.reverse {
        v.reverse();
    }
    v
}

/// The column selection after a click on `value` (Command: toggle; Shift: a range from the last
/// chosen; All: none).
pub fn select(sel: &mut Vec<String>, all: &[String], value: Option<&str>, command: bool, shift: bool) {
    let Some(value) = value else {
        sel.clear();
        return;
    };
    if command {
        if let Some(i) = sel.iter().position(|x| x == value) {
            sel.remove(i);
        } else {
            sel.push(value.to_string());
        }
    } else if shift
        && let Some(last) = sel.last()
        && let (Some(a), Some(b)) = (all.iter().position(|x| x == last), all.iter().position(|x| x == value))
    {
        let (a, b) = (a.min(b), a.max(b));
        *sel = all[a..=b].to_vec();
    } else {
        *sel = vec![value.to_string()];
    }
}

static DB: Mutex<Option<Db>> = Mutex::new(None);

fn db_path() -> Option<std::path::PathBuf> {
    Some(crate::pluginwin::settings_dir("Alchemy")?.join(DB_NAME))
}

/// The preset database (read once from disk).
pub fn with_db<R>(f: impl FnOnce(&mut Db) -> R) -> R {
    let mut g = DB.lock().unwrap_or_else(|e| e.into_inner());
    if g.is_none() {
        *g = Some(db_path().and_then(|p| std::fs::read_to_string(p).ok()).map(|t| Db::parse(&t)).unwrap_or_default());
    }
    f(g.as_mut().unwrap())
}

/// Changes the database and saves it at once.
pub fn edit_db<R>(f: impl FnOnce(&mut Db) -> R) -> R {
    with_db(|db| {
        let before = db.clone();
        let r = f(db);
        if *db != before
            && let Some(p) = db_path()
        {
            if let Some(d) = p.parent() {
                let _ = std::fs::create_dir_all(d);
            }
            let _ = std::fs::write(p, db.text());
        }
        r
    })
}

/// Refresh Library: the database read again from disk.
pub fn refresh() {
    *DB.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

/// The browser's state (in the window's state).
#[derive(Clone, Debug, Default)]
pub struct PbUi {
    pub q: Query,
    pub init: bool,
    /// The search field's text (applied with Enter or the magnifier).
    pub typed: String,
    pub edit: bool,
    /// Presets selected for editing.
    pub sel: Vec<String>,
    pub new_tag: Option<String>,
    pub star_drag: Option<String>,
}

const COL_BG: Color32 = rgb(0x16191e);
const HEAD: Color32 = rgb(0x2b2f36);

fn column(p: &mut Pane, r: Rect, title: &str, entries: &[String], sel: &[String], header_menu: bool, salt: &str) -> (Option<Option<String>>, Option<egui::Response>) {
    let pt = p.ui.painter().clone();
    pt.rect_filled(r, 0.0, COL_BG);
    let hr = Rect::from_min_size(r.min, vec2(r.width(), 18.0));
    let hresp = p.ui.interact(hr, egui::Id::unique(("alch-pb-head", p.t, salt)), Sense::click());
    pt.rect_filled(hr, 0.0, HEAD);
    pt.text(pos2(hr.min.x + 6.0, hr.center().y), Align2::LEFT_CENTER, title, look::regular(10.5), p.skin.text);
    if header_menu {
        crate::glyphs::paint(&pt, Rect::from_center_size(pos2(hr.max.x - 9.0, hr.center().y), vec2(10.0, 10.0)), crate::glyphs::ph::CARET_DOWN, 9.0, p.skin.dim);
    }
    let mut out = None;
    let body = Rect::from_min_max(pos2(r.min.x, hr.max.y), r.max);
    let mut child = p.ui.new_child(egui::UiBuilder::new().max_rect(body).layout(egui::Layout::top_down(egui::Align::Min)));
    egui::ScrollArea::vertical().id_salt(("alch-pb-col", p.t, salt)).auto_shrink([false, false]).show(&mut child, |ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        let row = |ui: &mut egui::Ui, text: &str, lit: bool| {
            let (rr, resp) = ui.allocate_exact_size(vec2(body.width() - 8.0, 17.0), Sense::click());
            if lit {
                ui.painter().rect_filled(rr, 0.0, BLUE);
            } else if resp.hovered() {
                ui.painter().rect_filled(rr, 0.0, rgb(0x262a31));
            }
            ui.painter().with_clip_rect(rr).text(pos2(rr.min.x + 6.0, rr.center().y), Align2::LEFT_CENTER, text, look::regular(10.5), Color32::WHITE);
            resp.clicked()
        };
        if row(ui, "All", sel.is_empty()) {
            out = Some(None);
        }
        for e in entries {
            if row(ui, e, sel.contains(e)) {
                out = Some(Some(e.clone()));
            }
        }
    });
    (out, header_menu.then_some(hresp))
}

/// Paints five stars for a rating (0: three white stars) and returns a new rating when clicked
/// or dragged (dragging left off the stars: 0).
fn stars(p: &mut Pane, r: Rect, rating: u8, name: &str, ui: &mut PbUi) -> Option<u8> {
    let pt = p.ui.painter().clone();
    let w = 11.0;
    for k in 0..5u8 {
        let c = pos2(r.min.x + 6.0 + k as f32 * w, r.center().y);
        let (on, col) = if rating == 0 { (k < 3, rgb(0xd8d8d8)) } else { (k < rating, ORANGE) };
        pt.text(c, Align2::CENTER_CENTER, if on { "★" } else { "☆" }, look::regular(10.0), if on { col } else { rgb(0x5a5f68) });
    }
    let resp = p.ui.interact(r, egui::Id::unique(("alch-pb-stars", p.t, name)), Sense::click_and_drag());
    let at = |x: f32| ((x - r.min.x) / w).ceil().clamp(0.0, 5.0) as u8;
    if resp.drag_started() {
        ui.star_drag = Some(name.to_string());
    }
    if let Some(pp) = resp.interact_pointer_pos() {
        if resp.clicked() {
            return Some(at(pp.x).max(1));
        }
        if resp.dragged() && ui.star_drag.as_deref() == Some(name) {
            return Some(if pp.x < r.min.x + 2.0 { 0 } else { at(pp.x) });
        }
    }
    if resp.drag_stopped() {
        ui.star_drag = None;
    }
    None
}

/// Browse view (y0..y0+h): the columns, Rating and Preset list, the search, Comments / User Tags
/// and the Edit / Close buttons. `names`: every preset; `cur`: the loaded one.
pub fn browser(p: &mut Pane, ui: &mut PbUi, names: &[String], cur: &str, artist: &str, y0: f32, w: f32, h: f32) {
    if !ui.init {
        ui.q = Query::new();
        ui.q.search = with_db(|db| db.search.clone());
        ui.typed = ui.q.search.clone();
        ui.init = true;
    }
    let _ = artist;
    let pt = p.ui.painter().clone();
    pt.rect_filled(p.rect(0.0, y0, w, h), 0.0, rgb(0x1c2027));
    let db = with_db(|db| db.clone());
    let m = p.ui.input(|i| i.modifiers);
    // the search field, its clear and search buttons; Edit / Close
    let sr = p.rect(12.0, y0 + 8.0, 260.0, 20.0);
    let te = crate::alchpresets::put_at(p.ui, sr, egui::TextEdit::singleline(&mut ui.typed).hint_text("Search"));
    let enter = te.lost_focus() && p.ui.input(|i| i.key_pressed(egui::Key::Enter));
    let clr = p.rect(276.0, y0 + 8.0, 20.0, 20.0);
    let cresp = p.ui.interact(clr, egui::Id::unique(("alch-pb-clear", p.t)), Sense::click());
    crate::glyphs::paint(&pt, clr, crate::glyphs::ph::X_CIRCLE, 13.0, if cresp.hovered() { Color32::WHITE } else { p.skin.dim });
    let mag = p.rect(298.0, y0 + 8.0, 20.0, 20.0);
    let mresp = p.ui.interact(mag, egui::Id::unique(("alch-pb-mag", p.t)), Sense::click());
    crate::glyphs::paint(&pt, mag, crate::glyphs::ph::MAGNIFYING_GLASS, 13.0, if mresp.hovered() { Color32::WHITE } else { p.skin.dim });
    if cresp.clicked() {
        ui.typed.clear();
    }
    if enter || mresp.clicked() || cresp.clicked() {
        ui.q.search = ui.typed.trim().to_string();
        let s = ui.q.search.clone();
        edit_db(|db| db.search = s);
    }
    let eb = p.rect(w - 136.0, y0 + 8.0, 60.0, 20.0);
    if crate::alchemyrack::flat(p, eb, "Edit", ui.edit, true, "pb-edit") {
        ui.edit = true;
        if ui.sel.is_empty() && !cur.is_empty() {
            ui.sel = vec![cur.to_string()];
        }
    }
    if ui.edit && crate::alchemyrack::flat(p, p.rect(w - 72.0, y0 + 8.0, 60.0, 20.0), "Close", false, true, "pb-close") {
        ui.edit = false;
    }
    let shown = list(&db, names, &ui.q);
    let top = y0 + 36.0;
    let has_cur = names.iter().any(|n| n == cur);
    let ch = h - 44.0 - if has_cur && !ui.edit { 30.0 } else { 0.0 };
    if ui.edit {
        edit_columns(p, ui, &db, names, &shown, top, w, ch);
    } else {
        // Category, Subcategory, two attribute columns
        let cw = (w - 24.0) * 0.14;
        let all_cats = values(&db, "Category", names, &[]);
        let (c, _) = column(p, p.rect(12.0, top, cw, ch), "Category", &all_cats, &ui.q.cat, false, "cat");
        if let Some(v) = c {
            select(&mut ui.q.cat, &all_cats, v.as_deref(), m.command, m.shift);
            ui.q.sub.clear();
        }
        let subs = values(&db, "Subcategory", names, &ui.q.cat);
        let (c, _) = column(p, p.rect(14.0 + cw, top, cw, ch), "Subcategory", &subs, &ui.q.sub, false, "sub");
        if let Some(v) = c {
            select(&mut ui.q.sub, &subs, v.as_deref(), m.command, m.shift);
        }
        for k in 0..2 {
            let a = ATTRS[ui.q.attr[k]];
            let vals = values(&db, a, names, &ui.q.cat);
            let (c, hresp) = column(p, p.rect(16.0 + cw * (2 + k) as f32 + 2.0 * k as f32, top, cw, ch), a, &vals, &ui.q.attr_sel[k], true, ["a0", "a1"][k]);
            if let Some(v) = c {
                select(&mut ui.q.attr_sel[k], &vals, v.as_deref(), m.command, m.shift);
            }
            if let Some(hr) = hresp {
                egui::Popup::menu(&hr).show_fit(|mu| {
                    for (i, n) in ATTRS.iter().enumerate() {
                        if mu.selectable_label(ui.q.attr[k] == i, *n).clicked() {
                            ui.q.attr[k] = i;
                            ui.q.attr_sel[k].clear();
                        }
                    }
                });
            }
        }
        preset_list(p, ui, &db, &shown, names.is_empty(), cur, 20.0 + cw * 4.0, top, w - 32.0 - cw * 4.0, ch);
    }
    if has_cur && !ui.edit {
        // the loaded preset's Comments and User Tags
        let y = top + ch + 6.0;
        let meta = db.meta(cur);
        p.text(12.0, y + 10.0, Align2::LEFT_CENTER, "Comments", 10.0, p.skin.dim);
        let mut c = meta.comment.clone();
        let r = crate::alchpresets::put_at(p.ui, p.rect(70.0, y, w * 0.45, 20.0), egui::TextEdit::singleline(&mut c).hint_text("Comments"));
        if r.changed() {
            let n = cur.to_string();
            edit_db(|db| db.meta_mut(&n).comment = c);
        }
        let tx = 80.0 + w * 0.45;
        let tb = p.rect(tx, y, 80.0, 20.0);
        let resp = crate::alchemyrack::field_btn(p, tb, "User Tags", "pb-tags", true);
        p.text(tx + 88.0, y + 10.0, Align2::LEFT_CENTER, &meta.tags.join(", "), 10.5, Color32::WHITE);
        tags_menu(&resp, ui, &db, &[cur.to_string()]);
    }
}

fn tags_menu(resp: &egui::Response, ui: &mut PbUi, db: &Db, names: &[String]) {
    let mut new_open = false;
    egui::Popup::menu(resp).close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside).show_fit(|mu| {
        if let Some(t) = ui.new_tag.as_mut() {
            mu.label("Enter New Tag");
            let te = mu.add(egui::TextEdit::singleline(t).desired_width(160.0));
            let enter = te.lost_focus() && mu.input(|i| i.key_pressed(egui::Key::Enter));
            mu.horizontal(|h| {
                if h.button("Cancel").clicked() {
                    new_open = false;
                    ui.new_tag = None;
                    h.close();
                } else if h.button("OK").clicked() || enter {
                    let t = ui.new_tag.take().unwrap_or_default();
                    let ns = names.to_vec();
                    edit_db(|db| db.new_tag(&ns, &t));
                    h.close();
                } else {
                    new_open = true;
                }
            });
            return;
        }
        if mu.button("New Tag…").clicked() {
            ui.new_tag = Some(String::new());
        }
        mu.separator();
        for t in &db.tags {
            let on = names.first().is_some_and(|n| db.meta(n).tags.contains(t));
            if mu.add(egui::Button::selectable(on, t.as_str())).clicked() {
                let (ns, t) = (names.to_vec(), t.clone());
                edit_db(|db| {
                    for n in &ns {
                        let has = db.meta(n).tags.contains(&t);
                        if has == on {
                            db.toggle_tag(n, &t);
                        }
                    }
                });
            }
        }
        if !db.tags.is_empty() {
            mu.separator();
            mu.menu_button_fit("Delete Tag From All Presets", |sm| {
                for t in &db.tags {
                    if sm.button(t).clicked() {
                        let t = t.clone();
                        edit_db(|db| db.delete_tag(&t));
                    }
                }
            });
        }
    });
    let _ = new_open;
}

#[allow(clippy::too_many_arguments)]
#[allow(clippy::too_many_arguments)]
fn preset_list(p: &mut Pane, ui: &mut PbUi, db: &Db, shown: &[String], lib_empty: bool, cur: &str, x: f32, y: f32, w: f32, h: f32) {
    let pt = p.ui.painter().clone();
    let r = p.rect(x, y, w, h);
    pt.rect_filled(r, 0.0, COL_BG);
    let rw = 66.0;
    let hr = Rect::from_min_size(r.min, vec2(rw, 18.0));
    let pr = Rect::from_min_max(pos2(r.min.x + rw + 2.0, r.min.y), pos2(r.max.x, r.min.y + 18.0));
    for (k, (hh, title)) in [(hr, "Rating".to_string()), (pr, format!("Preset ({})", shown.len()))].into_iter().enumerate() {
        let resp = p.ui.interact(hh, egui::Id::unique(("alch-pb-sort", p.t, k)), Sense::click());
        pt.rect_filled(hh, 0.0, HEAD);
        pt.text(pos2(hh.min.x + 6.0, hh.center().y), Align2::LEFT_CENTER, title, look::regular(10.5), p.skin.text);
        let active = ui.q.by_rating == (k == 0);
        if active {
            crate::glyphs::paint(&pt, Rect::from_center_size(pos2(hh.max.x - 9.0, hh.center().y), vec2(10.0, 10.0)), if ui.q.reverse { crate::glyphs::ph::CARET_UP } else { crate::glyphs::ph::CARET_DOWN }, 9.0, p.skin.dim);
        }
        if resp.clicked() {
            if active {
                ui.q.reverse = !ui.q.reverse;
            } else {
                ui.q.by_rating = k == 0;
                ui.q.reverse = false;
            }
        }
    }
    let body = Rect::from_min_max(pos2(r.min.x, r.min.y + 18.0), r.max);
    let rows = ((body.height() / 17.0) as usize).max(1);
    let off_id = egui::Id::unique(("alch-pb-off", p.t));
    let mut off: usize = p.ui.data(|d| d.get_temp(off_id)).unwrap_or(0);
    if p.ui.rect_contains_pointer(body) {
        let sc = p.ui.input(|i| i.smooth_scroll_delta.y);
        if sc.abs() > 0.5 {
            off = (off as i32 - (sc / 17.0).round() as i32).max(0) as usize;
        }
    }
    off = off.min(shown.len().saturating_sub(rows));
    p.ui.data_mut(|d| d.insert_temp(off_id, off));
    let m = p.ui.input(|i| i.modifiers);
    for (i, n) in shown.iter().enumerate().skip(off).take(rows) {
        let ry = body.min.y + (i - off) as f32 * 17.0;
        let row = Rect::from_min_size(pos2(pr.min.x, ry), vec2(pr.width(), 17.0));
        let resp = p.ui.interact(row, egui::Id::unique(("alch-pb-row", p.t, n)), Sense::click());
        let lit = n == cur || (ui.edit && ui.sel.contains(n));
        if lit {
            pt.rect_filled(row, 0.0, BLUE);
        } else if resp.hovered() {
            pt.rect_filled(row, 0.0, rgb(0x262a31));
        }
        let meta = db.meta(n);
        pt.with_clip_rect(row).text(pos2(row.min.x + 6.0, row.center().y), Align2::LEFT_CENTER, n, look::regular(10.5), Color32::WHITE);
        if !meta.category.is_empty() {
            pt.with_clip_rect(row).text(pos2(row.max.x - 6.0, row.center().y), Align2::RIGHT_CENTER, &meta.category, look::regular(9.5), if lit { Color32::WHITE } else { p.skin.dim });
        }
        if resp.clicked() {
            if ui.edit {
                select(&mut ui.sel, shown, Some(n), m.command, m.shift);
            } else {
                p.actions.push(format!("load:{n}"));
            }
        }
        let sr = Rect::from_min_size(pos2(r.min.x, ry), vec2(rw, 17.0));
        if let Some(v) = stars(p, sr, meta.rating, n, ui) {
            let n = n.clone();
            edit_db(|db| db.meta_mut(&n).rating = v);
        }
    }
    if shown.is_empty() {
        let (a, b) = if lib_empty { ("No presets in the library", "Factory presets and presets you save with Save As appear here") } else { ("No presets match", "Choose All in a column, or change the search") };
        pt.text(body.center() - vec2(0.0, 8.0), Align2::CENTER_CENTER, a, look::regular(12.0), p.skin.text);
        pt.text(body.center() + vec2(0.0, 9.0), Align2::CENTER_CENTER, b, look::regular(10.5), p.skin.dim);
    }
    pt.line_segment([pos2(hr.max.x + 1.0, r.min.y), pos2(hr.max.x + 1.0, r.max.y)], Stroke::new(1.0, HEAD));
}

/// Preset edit mode: six columns (Category, Subcategory, Articulation, Genre, Timbre, User Tags);
/// a click assigns (or, when all selected presets have it, removes) the entry for every
/// selected preset, saved at once. The presets list on the right selects.
#[allow(clippy::too_many_arguments)]
fn edit_columns(p: &mut Pane, ui: &mut PbUi, db: &Db, names: &[String], shown: &[String], top: f32, w: f32, ch: f32) {
    let cols = ["Category", "Subcategory", "Articulation", "Genre", "Timbre", "User Tags"];
    let cw = (w - 24.0) * 0.12;
    for (k, col) in cols.iter().enumerate() {
        let vals = values(db, col, names, &[]);
        let sel: Vec<String> = vals.iter().filter(|v| !ui.sel.is_empty() && ui.sel.iter().all(|n| has(db, n, col, v))).cloned().collect();
        let (c, _) = column(p, p.rect(12.0 + k as f32 * (cw + 2.0), top, cw, ch), col, &vals, &sel, false, ["e0", "e1", "e2", "e3", "e4", "e5"][k]);
        if let Some(Some(v)) = c {
            let (ns, col) = (ui.sel.clone(), col.to_string());
            let on = sel.contains(&v);
            edit_db(|db| {
                for n in &ns {
                    let m = db.meta_mut(n);
                    match col.as_str() {
                        "Category" => m.category = if on { String::new() } else { v.clone() },
                        "Subcategory" => m.sub = if on { String::new() } else { v.clone() },
                        "User Tags" => {
                            m.tags.retain(|t| t != &v);
                            if !on {
                                m.tags.push(v.clone());
                            }
                        }
                        a => {
                            let e = m.attrs.entry(a.to_string()).or_default();
                            e.retain(|t| t != &v);
                            if !on {
                                e.push(v.clone());
                            }
                        }
                    }
                }
            });
        }
    }
    let x = 12.0 + 6.0 * (cw + 2.0);
    preset_list(p, ui, db, shown, names.is_empty(), "", x, top, w - x - 12.0, ch);
    if let Some(n) = ui.sel.first() {
        let m = db.meta(n);
        p.text(12.0, top + ch + 14.0, Align2::LEFT_CENTER, &format!("{} selected · Sound Designer: {} · Sound Library: {}", ui.sel.len(), m.designer, m.library), 10.0, p.skin.dim);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> (Db, Vec<String>) {
        let mut db = Db::default();
        let names: Vec<String> = ["Analog Bass", "Deep Pad", "Glass Keys", "Acid Lead"].iter().map(|s| s.to_string()).collect();
        for (n, c, r) in [("Analog Bass", "Bass", 4), ("Deep Pad", "Pad", 0), ("Glass Keys", "Keys", 2), ("Acid Lead", "Lead", 4)] {
            let m = db.meta_mut(n);
            m.category = c.into();
            m.rating = r;
        }
        db.meta_mut("Deep Pad").comment = "warm analog bass-free pad".into();
        db.new_tag(&["Glass Keys".into()], "favourite");
        (db, names)
    }

    #[test]
    fn search_terms() {
        let (db, names) = sample();
        let q = |s: &str| list(&db, &names, &Query { search: s.into(), ..Query::new() });
        assert_eq!(q("analog"), vec!["Analog Bass", "Deep Pad"]);
        // analog -bass: Deep Pad has "bass" in its comment, so both go
        assert!(q("analog -bass").is_empty());
        assert_eq!(q("-bass"), vec!["Acid Lead", "Glass Keys"]);
        assert_eq!(q("****"), vec!["Acid Lead", "Analog Bass"]);
        assert_eq!(q("favourite"), vec!["Glass Keys"]);
    }

    #[test]
    fn rating_sort_and_columns() {
        let (db, names) = sample();
        let mut q = Query { by_rating: true, ..Query::new() };
        assert_eq!(list(&db, &names, &q), vec!["Acid Lead", "Analog Bass", "Glass Keys", "Deep Pad"]);
        q.reverse = true;
        assert_eq!(list(&db, &names, &q)[0], "Deep Pad");
        let q = Query { cat: vec!["Bass".into(), "Keys".into()], ..Query::new() };
        assert_eq!(list(&db, &names, &q), vec!["Analog Bass", "Glass Keys"]);
        let mut sel = vec!["Bass".to_string()];
        let all: Vec<String> = CATEGORIES.iter().map(|s| s.to_string()).collect();
        select(&mut sel, &all, Some("Guitar"), false, true);
        assert_eq!(sel, vec!["Bass", "Brass", "Drums", "FX", "Guitar"]);
        select(&mut sel, &all, Some("Brass"), true, false);
        assert!(!sel.contains(&"Brass".to_string()));
        select(&mut sel, &all, None, false, false);
        assert!(sel.is_empty());
    }

    #[test]
    fn tags_and_round_trip() {
        let (mut db, _) = sample();
        db.toggle_tag("Glass Keys", "favourite");
        assert!(db.meta("Glass Keys").tags.is_empty() && db.tags.contains(&"favourite".to_string()));
        db.new_tag(&["Deep Pad".into(), "Acid Lead".into()], "live");
        db.delete_tag("live");
        assert!(db.presets.values().all(|m| !m.tags.contains(&"live".to_string())));
        db.saved("Mine", Some("Analog Bass"), "");
        let m = db.meta("Mine");
        assert_eq!((m.category.as_str(), m.designer.as_str(), m.library.as_str(), m.rating), ("Bass", UNKNOWN_ARTIST, "User", 0));
        db.search = "pad -dark".into();
        db.meta_mut("Deep Pad").comment = "two\nlines = here".into();
        assert_eq!(Db::parse(&db.text()), db);
    }
    #[test]
    fn filter_list_load() {
        use lg_dsp::Plugin;
        // a user preset saved with Save As from a Bass preset, and one from the default
        let (mut db, mut names) = sample();
        db.saved("My Bass", Some("Analog Bass"), "");
        db.saved("My Init", Some("Factory Default"), "");
        names.extend(["My Bass".to_string(), "My Init".to_string()]);
        // Category Bass lists both Bass presets; the default's copy has no category
        let q = Query { cat: vec!["Bass".into()], ..Query::new() };
        assert_eq!(list(&db, &names, &q), vec!["Analog Bass", "My Bass"]);
        assert!(list(&db, &names, &Query::new()).contains(&"My Init".to_string()));
        // a Subcategory narrows it further (none set: an empty result, as Logic shows)
        let q = Query { cat: vec!["Bass".into()], sub: vec!["Analog".into()], ..Query::new() };
        assert!(list(&db, &names, &q).is_empty());
        // clicking the listed preset loads its file into the instrument
        let dir = std::env::temp_dir().join(format!("alch-pb-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = crate::pluginwin::setting_file(&dir, "My Bass");
        std::fs::write(&path, "94 0.25\n301 2\n").unwrap();
        let pairs = crate::pluginwin::read_setting(&path).unwrap();
        let mut a = lg_synth::alchemy::Alchemy::new(48000.0);
        for (id, v) in pairs {
            a.set(id, v);
        }
        assert_eq!((a.get(94), a.get(301)), (0.25, 2.0));
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn factory_presets_fill_an_empty_user_library() {
        let names: Vec<String> = lg_synth::alchemy_presets::names().into_iter().map(str::to_string).collect();
        assert!(names.len() >= 100);
        let mut db = Db::default();
        for m in lg_synth::alchemy_presets::all_meta() {
            let e = db.meta_mut(m.name);
            e.category = m.category.into();
            e.library = "Alchemist".into();
        }
        let q = Query { cat: vec!["Bass".into()], ..Query::new() };
        let bass = list(&db, &names, &q);
        assert!(bass.iter().any(|n| n == "Night Circuit Bass"));
        assert!(list(&db, &names, &Query::new()).len() >= 100);
    }
}
