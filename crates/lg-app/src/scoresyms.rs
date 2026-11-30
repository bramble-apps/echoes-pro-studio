//! The Event List's score symbols, as Logic's: under the MIDI events, the Score's own objects
//! in the region's range — text and lyrics (their position can be changed here, not their
//! text), dynamics, slurs and crescendi (start and length edited numerically), user rests,
//! clef changes and the global bar signs (repeat signs, one- and two-bar repeats, endings: they
//! can only be moved here). Rows are selected with a click (Shift / Ctrl adds), Select Similar
//! selects every object of the selected one's kind; Delete removes the selected. Undoable.

use egui::{pos2, vec2, Align2, Color32, Rect, Sense, Stroke};
use lg_core::score::{BarKind, Score, SymbolKind};

use crate::app::App;
use crate::look;

pub const COMMANDS: &[&str] = &[];

/// One row: a track symbol (index into its TrackScore's symbols) or a global bar sign.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Obj {
    Sym(usize),
    Bar(usize),
}

pub fn kind_name(k: SymbolKind) -> &'static str {
    match k {
        SymbolKind::Dynamic => "Dynamic",
        SymbolKind::Text => "Text",
        SymbolKind::Lyric => "Lyric",
        SymbolKind::Chord => "Chord",
        SymbolKind::Crescendo => "Crescendo",
        SymbolKind::Decrescendo => "Decrescendo",
        SymbolKind::SlurUp | SymbolKind::SlurDown => "Slur",
        SymbolKind::Clef => "Clef",
        SymbolKind::Ornament => "Ornament",
        SymbolKind::AutoText => "Auto Text",
        SymbolKind::Tuplet => "N-Tuplet",
        SymbolKind::ChordGrid => "Chord Grid",
        SymbolKind::Rest => "User Rest",
        SymbolKind::MultiRest => "Multirest",
    }
}

fn bar_name(k: BarKind) -> String {
    k.name().to_string()
}

/// The rows for a region on track `id` (ticks `a..b`): (tick, object, kind name, info).
pub fn rows(score: &Score, id: u64, a: u32, b: u32) -> Vec<(u32, Obj, String, String)> {
    let mut v = Vec::new();
    if let Some(ts) = score.track(id) {
        for (i, s) in ts.symbols.iter().enumerate().filter(|(_, s)| s.tick >= a && s.tick < b) {
            v.push((s.tick, Obj::Sym(i), kind_name(s.kind).to_string(), s.text.clone()));
        }
    }
    for (i, s) in score.bars.iter().enumerate().filter(|(_, s)| s.tick >= a && s.tick < b) {
        v.push((s.tick, Obj::Bar(i), bar_name(s.kind), s.text.clone()));
    }
    v.sort_by_key(|r| r.0);
    v
}

/// Moves an object to `tick` (its length stays).
pub fn move_to(score: &mut Score, id: u64, o: Obj, tick: u32) {
    match o {
        Obj::Sym(i) => {
            if let Some(s) = score.track_mut(id).symbols.get_mut(i) {
                s.tick = tick;
            }
        }
        Obj::Bar(i) => {
            if let Some(s) = score.bars.get_mut(i) {
                s.tick = tick;
            }
        }
    }
}

pub fn set_len(score: &mut Score, id: u64, o: Obj, len: u32) {
    match o {
        Obj::Sym(i) => {
            if let Some(s) = score.track_mut(id).symbols.get_mut(i) {
                s.len = len;
            }
        }
        Obj::Bar(i) => {
            if let Some(s) = score.bars.get_mut(i) {
                s.len = len;
            }
        }
    }
}

/// Deletes the objects (indexes stay right: highest first).
pub fn delete(score: &mut Score, id: u64, objs: &[Obj]) {
    let mut syms: Vec<usize> = objs.iter().filter_map(|o| if let Obj::Sym(i) = o { Some(*i) } else { None }).collect();
    let mut bars: Vec<usize> = objs.iter().filter_map(|o| if let Obj::Bar(i) = o { Some(*i) } else { None }).collect();
    syms.sort_unstable_by(|a, b| b.cmp(a));
    bars.sort_unstable_by(|a, b| b.cmp(a));
    let ts = score.track_mut(id);
    for i in syms {
        if i < ts.symbols.len() {
            ts.symbols.remove(i);
        }
    }
    for i in bars {
        if i < score.bars.len() {
            score.bars.remove(i);
        }
    }
}

/// An invisible user rest: its value text ends in " i" ("8 0 i"). It takes its time in the
/// score but isn't drawn and can't be clicked: only this Event List section shows and edits it.
pub fn is_invisible(text: &str) -> bool {
    text.split_whitespace().nth(2) == Some("i")
}

/// A user rest's value text made invisible (or visible again).
pub fn set_invisible(text: &str, on: bool) -> String {
    let mut w = text.split_whitespace();
    let base = w.next().unwrap_or("4");
    let dots = w.next().unwrap_or("0");
    if on { format!("{base} {dots} i") } else { format!("{base} {dots}") }
}

pub fn toggle_invisible(score: &mut Score, id: u64, i: usize) {
    if let Some(s) = score.track_mut(id).symbols.get_mut(i).filter(|s| s.kind == SymbolKind::Rest) {
        s.text = set_invisible(&s.text, !is_invisible(&s.text));
    }
}

/// Select Similar: every row of the same kind as `of`.
pub fn similar(rows: &[(u32, Obj, String, String)], of: Obj) -> Vec<Obj> {
    let Some(k) = rows.iter().find(|r| r.1 == of).map(|r| r.2.clone()) else { return Vec::new() };
    rows.iter().filter(|r| r.2 == k).map(|r| r.1).collect()
}

static SEL: std::sync::Mutex<Vec<Obj>> = std::sync::Mutex::new(Vec::new());

/// The section's height for `n` rows (none: 0).
pub fn height(n: usize) -> f32 {
    if n == 0 { 0.0 } else { (n as f32 * 20.0 + 30.0).min(200.0) }
}

/// The Event List's area split: the events above, the score symbols below (when there are any).
pub fn split(app: &App, area: Rect, t: usize, r: usize) -> (Rect, Rect) {
    let n = region_rows(app, t, r).len();
    let h = height(n);
    (Rect::from_min_max(area.min, pos2(area.max.x, area.max.y - h)), Rect::from_min_max(pos2(area.min.x, area.max.y - h), area.max))
}

fn region_rows(app: &App, t: usize, r: usize) -> Vec<(u32, Obj, String, String)> {
    let Some(p) = app.project.as_ref() else { return Vec::new() };
    let Some(tr) = p.tracks.get(t) else { return Vec::new() };
    let Some(rg) = tr.regions.get(r) else { return Vec::new() };
    rows(&p.score, tr.extra.id, rg.start, rg.start + rg.length)
}

/// Draws the score symbols section.
pub fn section(app: &mut App, ui: &mut egui::Ui, area: Rect, t: usize, r: usize) {
    if area.height() < 1.0 {
        return;
    }
    let list = region_rows(app, t, r);
    let Some(id) = app.project.as_ref().and_then(|p| p.tracks.get(t)).map(|tr| tr.extra.id) else { return };
    let sig = app.project.as_ref().map_or((4, 4), |p| p.signature);
    let p = ui.painter_at(area);
    p.rect_filled(area, 0.0, look::pane_bg());
    p.hline(area.x_range(), area.min.y, Stroke::new(1.0, look::line()));
    let mut sel = SEL.lock().map(|s| s.clone()).unwrap_or_default();
    sel.retain(|o| list.iter().any(|x| x.1 == *o));
    p.text(pos2(area.min.x + 8.0, area.min.y + 12.0), Align2::LEFT_CENTER, "Score Symbols", look::semibold(12.0), look::text());
    let mut changed: Option<(&str, Box<dyn FnOnce(&mut Score)>)> = None;
    let sim = Rect::from_min_size(pos2(area.max.x - 230.0, area.min.y + 3.0), vec2(110.0, 18.0));
    if ui.put(sim, egui::Button::new("Select Similar").small()).clicked() {
        if let Some(&first) = sel.first() {
            sel = similar(&list, first);
        }
    }
    let del = Rect::from_min_size(pos2(area.max.x - 112.0, area.min.y + 3.0), vec2(104.0, 18.0));
    if ui.put(del, egui::Button::new("Delete").small()).clicked() && !sel.is_empty() {
        let objs = sel.clone();
        sel.clear();
        changed = Some(("Delete Score Symbols", Box::new(move |s: &mut Score| delete(s, id, &objs))));
    }
    let body = Rect::from_min_max(pos2(area.min.x, area.min.y + 24.0), area.max);
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(body));
    child.set_clip_rect(body);
    egui::ScrollArea::vertical().id_salt(("evl-score", t, r)).auto_shrink([false, false]).show(&mut child, |ui| {
        for (k, (tick, o, kind, text)) in list.iter().enumerate() {
            let (row, resp) = ui.allocate_exact_size(vec2(body.width(), 20.0), Sense::click());
            let on = sel.contains(o);
            if on {
                ui.painter().rect_filled(row, 0.0, look::accent().gamma_multiply(0.45));
            } else if k % 2 == 1 {
                ui.painter().rect_filled(row, 0.0, Color32::from_white_alpha(6));
            }
            if resp.clicked() {
                let add = ui.input(|i| i.modifiers.shift || i.modifiers.command);
                if add {
                    if on { sel.retain(|x| x != o) } else { sel.push(*o) }
                } else {
                    sel = vec![*o];
                }
            }
            // Position: drag left / right a division at a time, or type it (double-click)
            let pr = Rect::from_min_size(row.min + vec2(8.0, 1.0), vec2(120.0, 18.0));
            let key = egui::Id::new(("evl-score-pos", t, r, k));
            let mut typing: Option<String> = ui.data(|d| d.get_temp(key));
            if let Some(txt) = typing.as_mut() {
                let ed = ui.put(pr, egui::TextEdit::singleline(txt).font(look::regular(12.0)));
                ed.request_focus();
                if ed.lost_focus() {
                    if let Some(tk) = crate::eventedit::parse_position(txt, sig) {
                        let o = *o;
                        changed = Some(("Move Score Symbol", Box::new(move |s: &mut Score| move_to(s, id, o, tk))));
                    }
                    ui.data_mut(|d| d.remove::<String>(key));
                } else {
                    ui.data_mut(|d| d.insert_temp(key, txt.clone()));
                }
            } else {
                let presp = ui.interact(pr, key.with("d"), Sense::click_and_drag()).on_hover_text("Drag or double-click to change the position");
                ui.painter().text(pr.left_center(), Align2::LEFT_CENTER, crate::app::bbdt(*tick, sig), look::regular(12.0), look::text());
                if presp.double_clicked() {
                    ui.data_mut(|d| d.insert_temp(key, crate::app::bbdt(*tick, sig)));
                }
                if presp.drag_stopped() {
                    let dx = ui.input(|i| i.pointer.press_origin().zip(i.pointer.interact_pos()).map_or(0.0, |(a, b)| b.x - a.x));
                    let steps = (dx / 6.0).round() as i64;
                    if steps != 0 {
                        let tk = (*tick as i64 + steps * (lg_core::events::PPQ / 4) as i64).max(0) as u32;
                        let o = *o;
                        changed = Some(("Move Score Symbol", Box::new(move |s: &mut Score| move_to(s, id, o, tk))));
                    }
                }
            }
            ui.painter().text(row.min + vec2(140.0, 10.0), Align2::LEFT_CENTER, kind, look::regular(12.0), look::text());
            // the text is shown, not edited here (Logic's); a user rest: Visible / Invisible
            if kind.as_str() == "User Rest" {
                let inv = is_invisible(text);
                let br = Rect::from_min_size(row.min + vec2(260.0, 1.0), vec2(80.0, 18.0));
                if ui.put(br, egui::Button::new(if inv { "Invisible" } else { "Visible" }).small().selected(inv)).on_hover_text("An invisible rest takes its time but isn't shown in the score").clicked() {
                    if let Obj::Sym(i) = *o {
                        changed = Some(("Rest Visibility", Box::new(move |s: &mut Score| toggle_invisible(s, id, i))));
                    }
                }
            } else {
                ui.painter().text(row.min + vec2(260.0, 10.0), Align2::LEFT_CENTER, text, look::regular(12.0), look::text_dim());
            }
            // Length (slurs, crescendi, repeat signs): drag up / down a division at a time
            let len = match o {
                Obj::Sym(i) => app.project.as_ref().and_then(|p| p.score.track(id)?.symbols.get(*i).map(|s| s.len)),
                Obj::Bar(i) => app.project.as_ref().and_then(|p| p.score.bars.get(*i).map(|s| s.len)),
            }
            .unwrap_or(0);
            let lr = Rect::from_min_size(pos2(row.max.x - 120.0, row.min.y + 1.0), vec2(110.0, 18.0));
            let lresp = ui.interact(lr, key.with("len"), Sense::drag()).on_hover_text("Drag up or down to change the length");
            ui.painter().text(lr.right_center(), Align2::RIGHT_CENTER, crate::app::bbdt_len(len, sig), look::regular(12.0), look::text());
            if lresp.drag_stopped() {
                let dy = ui.input(|i| i.pointer.press_origin().zip(i.pointer.interact_pos()).map_or(0.0, |(a, b)| a.y - b.y));
                let steps = (dy / 4.0).round() as i64;
                if steps != 0 {
                    let nl = (len as i64 + steps * (lg_core::events::PPQ / 4) as i64).max(0) as u32;
                    let o = *o;
                    changed = Some(("Score Symbol Length", Box::new(move |s: &mut Score| set_len(s, id, o, nl))));
                }
            }
        }
    });
    if let Ok(mut s) = SEL.lock() {
        *s = sel;
    }
    if let Some((what, f)) = changed {
        app.checkpoint(what);
        if let Some(p) = app.project.as_mut() {
            f(&mut p.score);
        }
        app.after_edit();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use lg_core::score::{BarSym, Symbol};

    #[test]
    fn invisible_user_rests() {
        assert!(!is_invisible("8 1"));
        assert!(is_invisible(&set_invisible("8 1", true)));
        assert_eq!(set_invisible("8 1 i", false), "8 1");
        assert_eq!(crate::score::rest_value("8 1 i").map(|v| (v.base, v.dots)), Some((8, 1)));
    }

    #[test]
    fn score_symbols_listed_moved_and_deleted() {
        let mut sc = Score::default();
        let ts = sc.track_mut(7);
        ts.symbols.push(Symbol { tick: 960, kind: SymbolKind::Lyric, text: "la".into(), ..Default::default() });
        ts.symbols.push(Symbol { tick: 1920, kind: SymbolKind::SlurUp, len: 480, ..Default::default() });
        ts.symbols.push(Symbol { tick: 2880, kind: SymbolKind::Lyric, text: "lo".into(), ..Default::default() });
        sc.bars.push(BarSym { tick: 3840, kind: BarKind::Repeat1, text: String::new(), len: 3840 });
        let r = rows(&sc, 7, 0, 7680);
        assert_eq!(r.len(), 4);
        // Select Similar from one lyric: both lyrics
        assert_eq!(similar(&r, Obj::Sym(0)), vec![Obj::Sym(0), Obj::Sym(2)]);
        // a repeat sign moved, a slur's length changed, text kept
        move_to(&mut sc, 7, Obj::Bar(0), 7680 - 960);
        set_len(&mut sc, 7, Obj::Sym(1), 960);
        assert_eq!(sc.bars[0].tick, 6720);
        assert_eq!(sc.track(7).unwrap().symbols[1].len, 960);
        delete(&mut sc, 7, &[Obj::Sym(0), Obj::Sym(2)]);
        assert_eq!(sc.track(7).unwrap().symbols.len(), 1);
    }
}
