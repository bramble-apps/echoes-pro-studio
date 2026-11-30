//! Chords, part 8: Edit Chord's Scale pop-up and MIDI Input button, region chords in the Session
//! Player Editor (select, Create Chord, Pencil, Tab, Paste, Halve/Double Chord Rhythm) and
//! trimmed chord groups.
//!
//! - Scale: each Chord track chord can have a scale (`Project::global.chord_scales`, by the chord's
//!   start tick; undoable with the chord edits).  A chord with none has the default for its type
//!   and the key signature ([`lg_players::chords::default_scale`]).  The Session Players take it
//!   with each chord ([`lg_players::chords::ChordAt::scale`]); the Bass Player's fills walk
//!   through the scale's non-chord tones.
//! - MIDI Input (Edit Chord): with the button on, the notes played on the MIDI input, once all
//!   released, replace the selected chord (only a single chord selected, the dialog open).
//! - Region chords are one name per bar in `spx.region_chords`; the editor's chord lane selects them
//!   (click, Shift-click), the shortcut menu / Pencil / Tab add them, Halve and Double Chord
//!   Rhythm lengthen or shorten them.

#[allow(unused_imports)]
use crate::menuscroll::{PopupFit as _, ResponseFit as _, UiFit as _};
use std::collections::BTreeSet;

use egui::{pos2, vec2, Align2, Color32, Rect, Sense};
use lg_players::chords::{self as lc, Chord};

use crate::app::App;
use crate::chordtrk::{self, Ct};
use crate::look;

/// Logic commands that work on region chords (Session Player Editor focused or a Session Player
/// region selected) as well as on the Chord track: Create Chord, Paste Chords, Halve / Double
/// Chord Rhythm (the Chord track's own handling comes first in `chordtrk::command`).
pub const COMMANDS: &[&str] = &["Create Chord", "Paste Chords", "Halve Chord Rhythm", "Double Chord Rhythm"];

/// The state of this file's features.
#[derive(Clone, Debug, Default)]
pub struct S {
    /// Edit Chord's MIDI Input button.
    pub midi_input: bool,
    held: BTreeSet<u8>,
    played: BTreeSet<u8>,
    /// The region whose chords were last clicked in the Session Player Editor (its keys and the
    /// chord commands apply), and the selected chords (bars).
    pub region: Option<(usize, usize)>,
    pub rsel: BTreeSet<usize>,
    /// Copied region chords.
    pub rclip: Vec<String>,
}

// ---------------------------------------------------------------- scales

/// The key (tonic pitch class, minor) in force at a tick.
fn key_at(app: &App, tick: u32) -> (u8, bool) {
    let bar = tick / app.bar_ticks().max(1);
    let k = app.project.as_ref().map_or("C major".into(), |p| lg_core::timeline::key_at(p, bar));
    let pc = lc::pitch_class(k.trim()).map_or(0, |x| x.0);
    let low = k.to_ascii_lowercase();
    (pc, low.contains("min") || (low.len() > 1 && low.trim_end().ends_with('m')))
}

/// The start of the chord a (possibly looped) chord at `tick` is a copy of.
fn source_start(c: &Ct, tick: u32) -> u32 {
    if c.index_at(tick).is_some() {
        return tick;
    }
    for &(a, to) in &c.loops {
        let Some(i) = c.index_at(a) else { continue };
        let Some((_, e)) = c.unit(i) else { continue };
        if tick >= a && tick < to && e > a {
            return a + (tick - a) % (e - a);
        }
    }
    tick
}

/// The name of the scale of the chord at (or looped from) `tick`: the one set in Edit Chord, or
/// the default for the chord and the key.
pub fn scale_name(app: &App, c: &Ct, tick: u32, chord_name: &str) -> String {
    let src = source_start(c, tick);
    if let Some(s) = c.scales.iter().find(|s| s.0 == src) {
        if lc::scale_by_name(&s.1).is_some() {
            return s.1.clone();
        }
    }
    match Chord::parse(chord_name) {
        Some(ch) => {
            let (k, minor) = key_at(app, tick);
            lc::default_scale(&ch, k, minor).to_string()
        }
        None => lc::SCALES[0].0.to_string(),
    }
}

/// The scale mask the players get with the chord at `tick`.
pub fn scale_mask_at(app: &App, c: &Ct, tick: u32, chord_name: &str) -> u16 {
    lc::scale_by_name(&scale_name(app, c, tick, chord_name)).unwrap_or(0)
}

/// Sets (or, with None, goes back to the default of) the scale of the chord starting at `at`.
pub fn set_scale(app: &mut App, at: u32, scale: Option<&str>) {
    let scale = scale.map(str::to_string);
    chordtrk::edit(app, "Edit Chord Scale", |c| {
        c.scales.retain(|s| s.0 != at);
        if let Some(n) = scale {
            if c.index_at(at).is_some() {
                c.scales.push((at, n));
            }
        }
    });
}

/// The Scale row of Edit Chord: label and pop-up (the caller ends the row).
pub fn scale_row(app: &mut App, ui: &mut egui::Ui, at: u32) {
    let c = app.project.as_ref().map(Ct::load).unwrap_or_default();
    let Some(i) = c.index_at(at) else { return };
    let cur = scale_name(app, &c, at, &c.chords[i].2);
    let explicit = c.scales.iter().any(|s| s.0 == at);
    ui.label("Scale:");
    let mut pick: Option<Option<&str>> = None;
    egui::ComboBox::from_id_salt("ec-scale").selected_text(cur.clone()).show_ui(ui, |ui| {
        if ui.selectable_label(!explicit, "Default for chord and key").clicked() {
            pick = Some(None);
        }
        for (n, _) in lc::SCALES {
            if ui.selectable_label(explicit && cur == n, n).clicked() {
                pick = Some(Some(n));
            }
        }
    });
    if let Some(p) = pick {
        set_scale(app, at, p);
    }
}

// ---------------------------------------------------------------- MIDI input

/// The chord for notes played together: the best fit for their pitch classes, the lowest note
/// the bass when it is not the root.
pub fn chord_from_notes(notes: &BTreeSet<u8>) -> Option<Chord> {
    let mut w = [0f32; 12];
    for n in notes {
        w[(*n % 12) as usize] = 1.0;
    }
    let low = notes.iter().next().map(|n| n % 12);
    let ch = crate::chordid::best_chord(&w, low)?;
    let bass = low.filter(|b| *b != ch.root && ch.mask & (1 << ((b + 12 - ch.root) % 12)) != 0);
    Some(Chord { bass, ..ch })
}

/// Edit Chord with MIDI Input on and a single chord selected: a chord played replaces it once
/// the keys are released.  Called for every MIDI message reaching the sequencer.
pub fn midi_in(app: &mut App, status: u8, a: u8, b: u8) {
    let on = status & 0xF0 == 0x90 && b > 0;
    let off = status & 0xF0 == 0x80 || (status & 0xF0 == 0x90 && b == 0);
    if !on && !off {
        return;
    }
    if !(app.ct.c8.midi_input && app.ct.edit.is_some() && app.ct.sel.len() == 1) {
        app.ct.c8.held.clear();
        app.ct.c8.played.clear();
        return;
    }
    if on {
        app.ct.c8.held.insert(a);
        app.ct.c8.played.insert(a);
        return;
    }
    app.ct.c8.held.remove(&a);
    if !app.ct.c8.held.is_empty() || app.ct.c8.played.is_empty() {
        return;
    }
    let played = std::mem::take(&mut app.ct.c8.played);
    let Some(ch) = chord_from_notes(&played) else { return };
    let Some(at) = app.ct.edit.as_ref().map(|d| d.at) else { return };
    let name = ch.name();
    chordtrk::edit(app, "Edit Chord", |c| {
        if let Some(j) = c.index_at(at) {
            c.chords[j].2 = name.clone();
        }
    });
    if let Some(d) = app.ct.edit.as_mut() {
        d.text = name;
        d.by_tab = false;
    }
}

/// Edit Chord's MIDI Input button.
pub fn midi_button(app: &mut App, ui: &mut egui::Ui) {
    let single = app.ct.sel.len() == 1;
    let on = app.ct.c8.midi_input;
    let r = ui.add_enabled(single, egui::Button::selectable(on, "MIDI Input")).on_hover_text("Play a chord on the MIDI input to replace the selected chord");
    if r.clicked() {
        app.ct.c8.midi_input = !on;
        app.ct.c8.held.clear();
        app.ct.c8.played.clear();
    }
}

// ---------------------------------------------------------------- chord groups

/// Trims the end of group `g` to `end`: the chords from there on no longer play (they are
/// removed), a chord across it is shortened.  False when nothing changes.
pub fn trim_group_end(c: &mut Ct, g: usize, end: u32) -> bool {
    let Some(&(a, l)) = c.groups.get(g) else { return false };
    if end <= a || end >= a + l {
        return false;
    }
    let mut out = Vec::new();
    for (s, len, n) in c.chords.drain(..) {
        if s >= a && s < a + l {
            if s >= end {
                continue;
            }
            out.push((s, len.min(end - s), n));
        } else {
            out.push((s, len, n));
        }
    }
    c.chords = out;
    c.groups[g] = (a, end - a);
    c.norm();
    true
}

/// Trims the start of group `g` to `start`: the chords before it no longer play, the chord across
/// it starts there.
pub fn trim_group_start(c: &mut Ct, g: usize, start: u32) -> bool {
    let Some(&(a, l)) = c.groups.get(g) else { return false };
    if start <= a || start >= a + l {
        return false;
    }
    let mut out = Vec::new();
    for (s, len, n) in c.chords.drain(..) {
        if s >= a && s < a + l {
            if s + len <= start {
                continue;
            }
            let ns = s.max(start);
            out.push((ns, len - (ns - s), n));
        } else {
            out.push((s, len, n));
        }
    }
    c.chords = out;
    c.groups[g] = (start, a + l - start);
    c.norm();
    true
}

/// The Chord track shortcut menu's items for a selected chord group: trim to the playhead.
pub fn menu_items(app: &mut App, ui: &mut egui::Ui) {
    let c = app.project.as_ref().map(Ct::load).unwrap_or_default();
    let Some(g) = app.ct.sel.iter().find_map(|&i| c.group_of(i)) else { return };
    let (a, l) = c.groups[g];
    let pos = app.position() as u32;
    if ui.add_enabled(pos > a && pos < a + l, egui::Button::new("Trim Chord Group End to Playhead")).clicked() {
        chordtrk::edit(app, "Trim Chord Group", |c| trim_group_end(c, g, pos));
        app.ct.sel.clear();
        ui.close();
    }
    if ui.add_enabled(pos > a && pos < a + l, egui::Button::new("Trim Chord Group Start to Playhead")).clicked() {
        chordtrk::edit(app, "Trim Chord Group", |c| trim_group_start(c, g, pos));
        app.ct.sel.clear();
        ui.close();
    }
}

// ---------------------------------------------------------------- region chords (text)

/// The regions' own chords as kept in an undo step (`Global::region_chords`).
pub fn pack(m: &std::collections::HashMap<(usize, usize), (bool, String)>) -> Vec<(u32, u32, bool, String)> {
    let mut v: Vec<_> = m.iter().map(|(k, x)| (k.0 as u32, k.1 as u32, x.0, x.1.clone())).collect();
    v.sort();
    v
}

pub fn unpack(v: &[(u32, u32, bool, String)]) -> std::collections::HashMap<(usize, usize), (bool, String)> {
    v.iter().map(|x| ((x.0 as usize, x.1 as usize), (x.2, x.3.clone()))).collect()
}

fn names(text: &str) -> Vec<String> {
    text.split_whitespace().filter(|w| Chord::parse(w).is_some()).map(str::to_string).collect()
}

/// Sets bar `bar`'s chord; bars before it that the text did not reach yet keep what plays there
/// (the text loops).
pub fn set_bar(text: &str, bar: usize, name: &str) -> String {
    let mut v = names(text);
    if v.is_empty() {
        v.push(name.to_string());
    }
    let n = v.len();
    while v.len() <= bar {
        let k = v.len();
        v.push(v[k % n].clone());
    }
    v[bar] = name.to_string();
    v.join(" ")
}

/// Tab: the chord after bar `bar`; the bar's own chord again when the text ends there.  The new
/// selection.
pub fn tab_next(text: &str, bar: usize) -> (String, usize) {
    let v = names(text);
    if v.is_empty() {
        return (text.to_string(), 0);
    }
    if bar + 1 < v.len() {
        return (v.join(" "), bar + 1);
    }
    let mut v = v;
    let last = v[bar.min(v.len() - 1)].clone();
    v.push(last);
    let n = v.len() - 1;
    (v.join(" "), n)
}

/// Halve Chord Rhythm: every chord twice as long (a second bar of each).
pub fn halve_rhythm(text: &str) -> String {
    names(text).iter().flat_map(|n| [n.clone(), n.clone()]).collect::<Vec<_>>().join(" ")
}

/// Double Chord Rhythm: every chord twice as fast (every second chord kept, so two bars hold
/// what four did).
pub fn double_rhythm(text: &str) -> String {
    let v = names(text);
    if v.len() < 2 {
        return v.join(" ");
    }
    v.iter().step_by(2).cloned().collect::<Vec<_>>().join(" ")
}

/// The chords `sel` (bars) of the text, in order.
pub fn picked(text: &str, sel: &BTreeSet<usize>) -> Vec<String> {
    let v = names(text);
    sel.iter().filter_map(|&i| v.get(i).cloned()).collect()
}

/// Pastes chords from bar `bar` on, over what is there.
pub fn paste_at(text: &str, bar: usize, clip: &[String]) -> String {
    let mut out = text.to_string();
    for (k, n) in clip.iter().enumerate() {
        out = set_bar(&out, bar + k, n);
    }
    out
}

// ---------------------------------------------------------------- region chords (app)

/// One undoable edit of a region's chord text; the region follows its own chords after it.
fn region_edit(app: &mut App, t: usize, r: usize, what: &str, f: impl FnOnce(&mut String)) {
    app.checkpoint(what);
    let mut text = app.spx.region_chords.get(&(t, r)).map(|x| x.1.clone()).filter(|s| !s.trim().is_empty()).unwrap_or_else(|| if app.chord_text.trim().is_empty() { crate::spx::default_progression(app) } else { app.chord_text.clone() });
    f(&mut text);
    app.spx.region_chords.insert((t, r), (true, text));
    crate::players::regenerate(app, t, r);
    app.dirty = true;
}

/// The chord a region plays in bar `b` (its chords loop), for Edit Chord.
pub fn region_bar(app: &App, t: usize, r: usize, b: usize) -> String {
    let text = app.spx.region_chords.get(&(t, r)).map(|x| x.1.clone()).filter(|s| !s.trim().is_empty()).unwrap_or_else(|| if app.chord_text.trim().is_empty() { crate::spx::default_progression(app) } else { app.chord_text.clone() });
    let v = names(&text);
    if v.is_empty() { String::new() } else { v[b % v.len()].clone() }
}

/// Edit Chord on a region chord: that bar's chord set (one undo step).
pub fn set_region_bar(app: &mut App, t: usize, r: usize, b: usize, name: &str) {
    region_edit(app, t, r, "Edit Chord", |text| *text = set_bar(text, b, name));
}

fn region_text(app: &App, t: usize, r: usize) -> String {
    app.spx.region_chords.get(&(t, r)).map(|x| x.1.clone()).unwrap_or_default()
}

/// Create Chord in the Session Player Editor: the key's tonic at the bar of `tick`.
pub fn create_region_chord(app: &mut App, t: usize, r: usize, tick: u32) {
    let Some(start) = app.project.as_ref().and_then(|p| p.tracks.get(t)?.regions.get(r)).map(|x| x.start) else { return };
    let bar_t = app.bar_ticks().max(1);
    let bar = (tick.saturating_sub(start) / bar_t) as usize;
    let (k, minor) = key_at(app, tick);
    let name = if minor { Chord::minor(k).name() } else { Chord::major(k).name() };
    region_edit(app, t, r, "Create Region Chord", |s| *s = set_bar(s, bar, &name));
    app.ct.c8.region = Some((t, r));
    app.ct.c8.rsel = [bar].into();
    app.ct.focus = false;
}

/// Halve (or Double) Chord Rhythm of a region's chords.
pub fn rhythm_region(app: &mut App, t: usize, r: usize, halve: bool) -> bool {
    if region_text(app, t, r).trim().is_empty() {
        return false;
    }
    region_edit(app, t, r, if halve { "Halve Chord Rhythm" } else { "Double Chord Rhythm" }, |s| *s = if halve { halve_rhythm(s) } else { double_rhythm(s) });
    app.ct.c8.rsel.clear();
    true
}

/// The player regions the region-chord commands act on: the editor's region when its chords
/// were clicked last, else the selected Session Player regions.
fn targets(app: &App) -> Vec<(usize, usize)> {
    if let Some(x) = app.ct.c8.region.filter(|x| app.players.contains_key(x)) {
        return vec![x];
    }
    app.region_selection().into_iter().filter(|x| app.players.contains_key(x)).collect()
}

/// The chord commands on region chords (see [`COMMANDS`]).  False when they do not apply.
pub fn command(app: &mut App, name: &str) -> bool {
    let tg = targets(app);
    let Some(&(t, r)) = tg.first() else { return false };
    match name {
        "Halve Chord Rhythm" | "Double Chord Rhythm" => {
            let halve = name.starts_with("Halve");
            let mut any = false;
            for (t, r) in tg {
                any |= rhythm_region(app, t, r, halve);
            }
            any
        }
        "Create Chord" if app.ct.c8.region.is_some() => {
            let at = app.position() as u32;
            let (s, e) = app.project.as_ref().and_then(|p| p.tracks.get(t)?.regions.get(r)).map_or((0, 0), |x| (x.start, x.start + x.length));
            create_region_chord(app, t, r, at.clamp(s, e.saturating_sub(1).max(s)));
            true
        }
        "Paste Chords" if app.ct.c8.region.is_some() && !app.ct.c8.rclip.is_empty() => {
            let bar = app.ct.c8.rsel.iter().next().copied().unwrap_or(0);
            let clip = app.ct.c8.rclip.clone();
            region_edit(app, t, r, "Paste Region Chords", |s| *s = paste_at(s, bar, &clip));
            true
        }
        _ => false,
    }
}

/// The region chords lane of the Session Player Editor: click / Shift-click select, the Pencil
/// adds a chord, Tab adds the next, the shortcut menu has Create Chord, Copy, Paste and Delete.
pub fn region_lane(app: &mut App, ui: &mut egui::Ui, t: usize, r: usize, lane: Rect, x_of: &dyn Fn(u32) -> f32, start: u32, len: u32) {
    let bar_t = app.bar_ticks().max(1);
    let text = region_text(app, t, r);
    let n = names(&text).len();
    let mine = app.ct.c8.region == Some((t, r));
    let shown = n.max(1);
    let p = ui.painter_at(lane);
    let bars = len.div_ceil(bar_t) as usize;
    let pencil = app.tool == crate::edit::Tool::Pencil;
    let shift = ui.input(|i| i.modifiers.shift);
    for b in 0..bars {
        let x0 = x_of(start + b as u32 * bar_t);
        let x1 = x_of(start + (b as u32 + 1) * bar_t).min(lane.max.x);
        let cell = Rect::from_min_max(pos2(x0, lane.min.y), pos2(x1, lane.max.y));
        if cell.width() < 1.0 {
            continue;
        }
        let selected = mine && app.ct.c8.rsel.contains(&b);
        if selected {
            p.rect_filled(cell.shrink2(vec2(0.5, 1.0)), 2.0, look::button_on());
            if let Some(n) = names(&text).get(b % shown) {
                p.text(pos2(x0 + 3.0, cell.center().y), Align2::LEFT_CENTER, n, look::semibold(11.0), Color32::WHITE);
            }
        }
        let resp = ui.interact(cell, ui.scope_id().with(("sp-rchord", t, r, b)), Sense::click());
        if resp.clicked() {
            app.ct.c8.region = Some((t, r));
            app.ct.focus = false;
            app.ct.sel.clear();
            if pencil {
                let at = start + b as u32 * bar_t;
                create_region_chord(app, t, r, at);
            } else if shift && mine {
                // from the nearest selected chord to this one
                let near = app.ct.c8.rsel.iter().min_by_key(|&&s| s.abs_diff(b)).copied().unwrap_or(b);
                let (lo, hi) = (near.min(b), near.max(b));
                app.ct.c8.rsel.extend(lo..=hi);
            } else {
                app.ct.c8.rsel = [b].into();
            }
        }
        // (a double-click opens Edit Chord on that bar's chord, as on the Chord track)
        if resp.double_clicked() && !pencil {
            app.ct.edit = Some(crate::chordtrk::EditDlg { at: start + b as u32 * bar_t, text: region_bar(app, t, r, b), select_all: true, by_tab: false, region: Some((t, r, b)) });
        }
        if resp.secondary_clicked() {
            app.ct.c8.region = Some((t, r));
            if !app.ct.c8.rsel.contains(&b) {
                app.ct.c8.rsel = [b].into();
            }
        }
        resp.context_menu_fit(|ui| {
            if ui.button("Create Chord").clicked() {
                create_region_chord(app, t, r, start + b as u32 * bar_t);
                ui.close();
            }
            let any = !app.ct.c8.rsel.is_empty();
            if ui.add_enabled(any, egui::Button::new("Copy")).clicked() {
                app.ct.c8.rclip = picked(&region_text(app, t, r), &app.ct.c8.rsel);
                ui.close();
            }
            if ui.add_enabled(!app.ct.c8.rclip.is_empty(), egui::Button::new("Paste")).clicked() {
                let clip = app.ct.c8.rclip.clone();
                region_edit(app, t, r, "Paste Region Chords", |s| *s = paste_at(s, b, &clip));
                app.ct.c8.rsel = (b..b + app.ct.c8.rclip.len()).collect();
                ui.close();
            }
            ui.separator();
            if ui.button("Halve Chord Rhythm").clicked() {
                rhythm_region(app, t, r, true);
                ui.close();
            }
            if ui.button("Double Chord Rhythm").clicked() {
                rhythm_region(app, t, r, false);
                ui.close();
            }
        });
    }
    // Tab: the next region chord
    if mine && app.ct.c8.rsel.len() == 1 && ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Tab)) {
        let bar = *app.ct.c8.rsel.iter().next().unwrap_or(&0);
        let mut sel = bar;
        region_edit(app, t, r, "Create Region Chord", |s| {
            let (ns, k) = tab_next(s, bar);
            *s = ns;
            sel = k;
        });
        app.ct.c8.rsel = [sel].into();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn notes(v: &[u8]) -> BTreeSet<u8> {
        v.iter().copied().collect()
    }

    #[test]
    fn scale_defaults_and_choice_are_stored_and_undone() {
        let mut app = crate::tm::test_app();
        app.chord_text = "C Dm G7 Eb7".into();
        chordtrk::sync(&mut app);
        let c = Ct::load(app.project.as_ref().unwrap());
        // a new chord has the default for its type and the key (the test project is in C)
        assert_eq!(scale_name(&app, &c, 0, "C"), "Major (Ionian)");
        assert_eq!(scale_name(&app, &c, 3840, "Dm"), "Dorian");
        assert_eq!(scale_name(&app, &c, 3840 * 2, "G7"), "Mixolydian");
        assert_eq!(scale_name(&app, &c, 3840 * 3, "Eb7"), "Mixolydian");
        set_scale(&mut app, 3840, Some("Phrygian"));
        let c = Ct::load(app.project.as_ref().unwrap());
        assert_eq!(c.scales, vec![(3840, "Phrygian".to_string())]);
        assert_eq!(scale_name(&app, &c, 3840, "Dm"), "Phrygian");
        // the players get it with the chord
        let playing = chordtrk::playing(&app).unwrap();
        assert_eq!(playing[1].scale, lc::scale_by_name("Phrygian").unwrap());
        assert_eq!(playing[0].scale, lc::scale_by_name("Major (Ionian)").unwrap());
        // undo goes back to the default
        app.undo();
        let c = Ct::load(app.project.as_ref().unwrap());
        assert!(c.scales.is_empty());
        // setting it back to the default clears it
        set_scale(&mut app, 3840, Some("Locrian"));
        set_scale(&mut app, 3840, None);
        assert!(Ct::load(app.project.as_ref().unwrap()).scales.is_empty());
    }

    #[test]
    fn scales_follow_moved_chords_and_vanish_with_deleted_ones() {
        let mut c = Ct { chords: vec![(0, 3840, "C".into()), (3840, 3840, "Am".into())], scales: vec![(3840, "Dorian".into())], ..Default::default() };
        let sel: BTreeSet<usize> = [1].into();
        c.move_by(&sel, 3840);
        assert_eq!(c.scales, vec![(7680, "Dorian".to_string())]);
        c.delete(&[c.index_at(7680).unwrap()].into());
        assert!(c.scales.is_empty());
    }

    #[test]
    fn looped_chords_share_the_scale() {
        let app = crate::tm::test_app();
        let mut c = Ct { chords: vec![(0, 3840, "Dm".into()), (3840, 3840, "G".into())], groups: vec![(0, 7680)], loops: vec![(0, 3840 * 6)], scales: vec![(0, "Phrygian".into())], ..Default::default() };
        c.norm();
        assert_eq!(scale_name(&app, &c, 3840 * 2, "Dm"), "Phrygian");
        assert_eq!(scale_name(&app, &c, 3840 * 4, "Dm"), "Phrygian");
        assert_eq!(scale_name(&app, &c, 3840 * 3, "G"), "Mixolydian");
    }

    #[test]
    fn chords_from_played_notes() {
        assert_eq!(chord_from_notes(&notes(&[60, 64, 67])).unwrap().name(), "C");
        assert_eq!(chord_from_notes(&notes(&[57, 60, 64])).unwrap().name(), "Am");
        assert_eq!(chord_from_notes(&notes(&[43, 48, 52, 55])).unwrap().name(), "C/G");
        assert_eq!(chord_from_notes(&notes(&[55, 59, 62, 65])).unwrap().name(), "G7");
        assert!(chord_from_notes(&notes(&[])).is_none());
    }

    fn press(app: &mut App, v: &[u8]) {
        for &n in v {
            midi_in(app, 0x90, n, 90);
        }
        for &n in v {
            midi_in(app, 0x80, n, 0);
        }
    }

    #[test]
    fn midi_input_replaces_a_single_selected_chord_with_the_dialog_open() {
        let mut app = crate::tm::test_app();
        app.chord_text = "C G F".into();
        chordtrk::sync(&mut app);
        let names_of = |app: &App| Ct::load(app.project.as_ref().unwrap()).chords.iter().map(|c| c.2.clone()).collect::<Vec<_>>();
        app.ct.sel = [1].into();
        // the dialog is closed: nothing happens
        app.ct.c8.midi_input = true;
        press(&mut app, &[57, 60, 64]);
        assert_eq!(names_of(&app), ["C", "G", "F"]);
        // open, button off: nothing
        app.ct.edit = Some(chordtrk::EditDlg { at: 3840, text: "G".into(), select_all: false, by_tab: false, region: None });
        app.ct.c8.midi_input = false;
        press(&mut app, &[57, 60, 64]);
        assert_eq!(names_of(&app), ["C", "G", "F"]);
        // on: the chord is replaced once the keys are up (not before)
        app.ct.c8.midi_input = true;
        midi_in(&mut app, 0x90, 57, 90);
        midi_in(&mut app, 0x90, 60, 90);
        midi_in(&mut app, 0x90, 64, 90);
        midi_in(&mut app, 0x80, 57, 0);
        assert_eq!(names_of(&app), ["C", "G", "F"]);
        midi_in(&mut app, 0x80, 60, 0);
        midi_in(&mut app, 0x90, 64, 0);
        assert_eq!(names_of(&app), ["C", "Am", "F"]);
        assert_eq!(app.ct.edit.as_ref().unwrap().text, "Am");
        // a group (several chords selected): not replaced
        app.ct.sel = [0, 1].into();
        press(&mut app, &[62, 65, 69]);
        assert_eq!(names_of(&app), ["C", "Am", "F"]);
        // it is one undo step
        app.ct.sel = [2].into();
        app.ct.edit = Some(chordtrk::EditDlg { at: 7680, text: "F".into(), select_all: false, by_tab: false, region: None });
        press(&mut app, &[62, 65, 69]);
        assert_eq!(names_of(&app), ["C", "Am", "Dm"]);
        app.undo();
        assert_eq!(names_of(&app), ["C", "Am", "F"]);
    }

    #[test]
    fn groups_are_trimmed_so_only_some_chords_play() {
        let mut c = Ct { chords: (0..4).map(|i| (i * 3840, 3840, ["C", "Am", "F", "G"][i as usize].to_string())).collect(), groups: vec![(0, 3840 * 4)], ..Default::default() };
        assert!(trim_group_end(&mut c, 0, 3840 * 2 + 1000));
        assert_eq!(c.chords.iter().map(|x| x.2.as_str()).collect::<Vec<_>>(), ["C", "Am", "F"]);
        assert_eq!(c.chords[2].1, 1000);
        assert_eq!(c.groups, vec![(0, 3840 * 2 + 1000)]);
        assert!(trim_group_start(&mut c, 0, 3840 + 500));
        assert_eq!(c.chords.iter().map(|x| (x.0, x.2.as_str())).collect::<Vec<_>>(), [(4340, "Am"), (7680, "F")]);
        assert_eq!(c.chords[0].1, 3840 - 500);
        assert!(!trim_group_end(&mut c, 0, 0));
    }

    #[test]
    fn region_chord_text_edits() {
        assert_eq!(set_bar("C F", 1, "G"), "C G");
        assert_eq!(set_bar("C F", 4, "G"), "C F C F G", "bars before keep what the loop played");
        assert_eq!(set_bar("", 0, "Am"), "Am");
        assert_eq!(tab_next("C F", 0), ("C F".to_string(), 1));
        assert_eq!(tab_next("C F", 1), ("C F F".to_string(), 2));
        assert_eq!(halve_rhythm("C Am"), "C C Am Am");
        assert_eq!(double_rhythm("C C Am Am"), "C Am");
        assert_eq!(double_rhythm("C"), "C");
        assert_eq!(paste_at("C F G", 1, &["Am".into(), "Dm".into(), "E".into()]), "C Am Dm E");
        assert_eq!(picked("C F G", &[0, 2].into()), ["C", "G"]);
    }

    fn player_region(app: &mut App) -> (usize, usize) {
        crate::players::new_track(app, false);
        let t = app.selected_track.unwrap();
        (t, 0)
    }

    #[test]
    fn region_chords_create_tab_paste_halve_and_undo() {
        let mut app = crate::tm::test_app();
        let (t, r) = player_region(&mut app);
        app.spx.region_chords.insert((t, r), (true, "C F".into()));
        let start = app.project.as_ref().unwrap().tracks[t].regions[r].start;
        let bar = app.bar_ticks();
        // Create Chord at bar 3: the key's tonic, the bars before it kept
        create_region_chord(&mut app, t, r, start + 2 * bar + 10);
        assert_eq!(region_text(&app, t, r), "C F C");
        assert_eq!(app.ct.c8.rsel, [2].into());
        // the Create Chord command works for the focused region
        assert!(command(&mut app, "Create Chord"));
        // halve / double through the commands (the region is focused)
        app.spx.region_chords.insert((t, r), (true, "C F".into()));
        assert!(command(&mut app, "Halve Chord Rhythm"));
        assert_eq!(region_text(&app, t, r), "C C F F");
        assert!(command(&mut app, "Double Chord Rhythm"));
        assert_eq!(region_text(&app, t, r), "C F");
        // the players followed: the region has notes over the new chords
        assert!(!app.project.as_ref().unwrap().tracks[t].regions[r].notes.is_empty());
        // paste at the selected bar
        app.ct.c8.rclip = vec!["G".into(), "Am".into()];
        app.ct.c8.rsel = [1].into();
        assert!(command(&mut app, "Paste Chords"));
        assert_eq!(region_text(&app, t, r), "C G Am");
        app.undo();
        assert_eq!(region_text(&app, t, r), "C F");
    }

    #[test]
    fn halve_and_double_reach_selected_session_player_regions() {
        let mut app = crate::tm::test_app();
        let (t, r) = player_region(&mut app);
        app.spx.region_chords.insert((t, r), (true, "C Am".into()));
        app.select_regions(vec![(t, r)]);
        app.ct.c8.region = None;
        assert!(command(&mut app, "Halve Chord Rhythm"));
        assert_eq!(region_text(&app, t, r), "C C Am Am");
    }
}
