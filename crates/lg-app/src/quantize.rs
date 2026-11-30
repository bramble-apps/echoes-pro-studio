//! Quantize, every path: Logic 13's whole value list (plain, triplets, 1/8 and 1/16 Swing A–F,
//! 5-/7-/9-Tuplets, the mixed values, groove templates; lg-core groove.rs) in the Piano Roll's and
//! the Score's Time Quantize pop-ups, the region's right-click Quantize ▸ submenu (Triplets,
//! Swing Presets, n-Tuplets and Mixed), and the "Quantize <value>" key commands.
//!
//! In a MIDI editor a choice quantizes the selected notes (all with none selected) at once, with
//! the editor's Strength and Swing (one undo step, and Dequantize puts them back); on regions it
//! sets their Quantize parameter, which is non-destructive and live (playback applies it,
//! RegionProps::apply; a new value replaces the old, Off restores the recorded timing).

use std::collections::HashMap;
use std::sync::Mutex;

use lg_core::groove;

use crate::app::App;

/// The key commands added here (the plain ones are midifunc.rs's).
pub const COMMANDS: &[&str] = &[
    "Quantize 1/16 Swing A", "Quantize 1/16 Swing B", "Quantize 1/16 Swing C", "Quantize 1/16 Swing D", "Quantize 1/16 Swing E", "Quantize 1/16 Swing F",
    "Quantize 1/8 Swing A", "Quantize 1/8 Swing B", "Quantize 1/8 Swing C", "Quantize 1/8 Swing D", "Quantize 1/8 Swing E", "Quantize 1/8 Swing F",
    "Quantize 5-Tuplet/4", "Quantize 5-Tuplet/8", "Quantize 7-Tuplet", "Quantize 9-Tuplet",
];

/// Note positions before a note quantize, by region start: (pitch, quantized pos, original pos).
static ORIGINAL: Mutex<Option<HashMap<u32, Vec<(u8, u32, u32)>>>> = Mutex::new(None);

/// The values a Time Quantize pop-up lists: Logic's, then the project's groove templates.
pub fn values(app: &App) -> Vec<(String, u32)> {
    crate::groovecmd::quantize_values(app)
}

/// A value's grid step in ticks (the finest for mixed values; a 1/16 for Off and grooves).
pub fn step(q: u32) -> u32 {
    if q == 0 || groove::groove_index(q).is_some() {
        return 240;
    }
    groove::grids(q, 50).iter().map(|g| g.0).fold(f64::MAX, f64::min).round().max(1.0) as u32
}

/// Quantizes notes (the editor's selection, all with none selected) to `q` with the editor's
/// Strength and Swing. One undo step; Dequantize restores them. False: no MIDI region.
pub fn quantize_notes(app: &mut App, q: u32) -> bool {
    if q == 0 {
        return false;
    }
    let (strength, swing) = (app.roll_strength, app.roll_swing);
    let points = groove::groove_index(q).and_then(|k| groove::resolve(app.project.as_ref()?, k));
    if groove::groove_index(q).is_some() && points.is_none() {
        app.tell("That groove template's source region is gone");
        return true;
    }
    let mut record: Vec<(u32, Vec<(u8, u32, u32)>)> = Vec::new();
    let done = crate::midifunc::edit(app, "Quantize", |notes, sel, i| {
        let before: Vec<u32> = notes.iter().map(|n| n.pos).collect();
        match &points {
            Some(g) => {
                for (k, n) in notes.iter_mut().enumerate() {
                    if sel.is_empty() || sel.contains(&k) {
                        *n = groove::apply(n, g, strength, 0, 0);
                    }
                }
            }
            None => lg_core::functions::quantize_value_q(notes, sel, i.start, q, strength, swing),
        }
        let moved: Vec<(u8, u32, u32)> = notes.iter().zip(&before).filter(|(n, b)| n.pos != **b).map(|(n, b)| (n.pitch, n.pos, *b)).collect();
        record.push((i.start, moved));
    });
    if let Ok(mut m) = ORIGINAL.lock() {
        let m = m.get_or_insert_with(HashMap::new);
        for (start, moved) in record {
            let e = m.entry(start).or_default();
            for (pitch, now, orig) in moved {
                // (a note quantized twice keeps its first original)
                let orig = match e.iter().position(|x| x.0 == pitch && x.1 == orig) {
                    Some(j) => e.remove(j).2,
                    None => orig,
                };
                e.push((pitch, now, orig));
            }
        }
    }
    done
}

/// Dequantize in a MIDI editor: the notes quantized here go back to where they were.
pub fn dequantize_notes(app: &mut App) -> bool {
    let map = ORIGINAL.lock().ok().and_then(|m| m.clone()).unwrap_or_default();
    crate::midifunc::edit(app, "Dequantize", |notes, sel, i| {
        let Some(list) = map.get(&i.start) else { return };
        // (each recorded note used once: notes quantized onto the same point stay apart)
        let mut used = vec![false; list.len()];
        for (k, n) in notes.iter_mut().enumerate() {
            if sel.is_empty() || sel.contains(&k) {
                if let Some(j) = (0..list.len()).find(|&j| !used[j] && list[j].0 == n.pitch && list[j].1 == n.pos) {
                    used[j] = true;
                    n.pos = list[j].2;
                }
            }
        }
    })
}

/// A Time Quantize choice in a MIDI editor (Piano Roll, Score, Event List, Step Editor): the
/// value is kept and applied to the notes at once (Off only sets the value).
pub fn choose_notes(app: &mut App, q: u32) {
    app.roll_quantize = q;
    if q != 0 {
        quantize_notes(app, q);
    }
}

/// A Quantize choice on the selected regions: their (non-destructive) Quantize parameter; a
/// swing preset also sets Q-Swing; audio regions are flex-quantized.
pub fn choose_regions(app: &mut App, q: u32) -> bool {
    let sel = app.region_selection();
    if sel.is_empty() {
        return false;
    }
    app.checkpoint("Quantize");
    if let Some(p) = app.project.as_mut() {
        for (t, r) in sel {
            if let Some(rg) = p.tracks.get_mut(t).and_then(|tr| tr.regions.get_mut(r)) {
                rg.props.quantize = q;
                if let Some((_, sw)) = groove::grid(q, 50).filter(|_| q & groove::SWING != 0) {
                    rg.props.swing = sw;
                }
            }
        }
    }
    app.after_edit();
    crate::groovecmd::after_quantize_choice(app, q);
    true
}

/// The "Quantize <value>" key commands for every value.
pub fn command(app: &mut App, name: &str) -> bool {
    let Some(q) = name.strip_prefix("Quantize ").and_then(groove::value_named) else { return false };
    if crate::midifunc::roll_ctx(app) {
        choose_notes(app, q);
        true
    } else {
        choose_regions(app, q)
    }
}

/// The current value a Quantize submenu ticks: the editor's, or the selected region's.
fn current(app: &App) -> u32 {
    if app.midi.menu_roll {
        return app.roll_quantize;
    }
    app.selected_region.and_then(|(t, r)| app.project.as_ref()?.tracks.get(t)?.regions.get(r)).map_or(0, |g| g.props.quantize)
}

/// Right-click menus' Quantize ▸ (with its Triplets / Swing Presets / n-Tuplets and Mixed
/// submenus) and Set Nudge Value to ▸: their short leaf labels ("1/8 Note") run here instead of
/// the generic fall-through. True when `it` was one of them.
pub fn menu_ui(app: &mut App, ui: &mut egui::Ui, it: &crate::menus::Item) -> bool {
    let is_q = it.label == "Quantize" && it.children.iter().any(|c| c.label == "Off");
    let is_nudge = it.label == "Set Nudge Value to" && !it.children.is_empty();
    if !is_q && !is_nudge {
        return false;
    }
    let mut fired: Option<String> = None;
    let cur = current(app);
    ui.menu_button(crate::shown_name(&it.label), |ui| {
        crate::menuscroll::fit(ui, |ui| leaves(app, ui, &it.children, is_q, cur, &mut fired));
    });
    if let Some(l) = fired {
        if is_nudge {
            let v = match l.as_str() {
                "Frame" => "SMPTE Frame",
                "1/2 Frame" => "0.5 SMPTE Frame",
                "5 Frames" => "5 SMPTE Frame",
                x => x,
            };
            app.command(ui.ctx(), &format!("Set Nudge Value to {v}"));
        } else if let Some(q) = groove::value_named(&l) {
            if app.midi.menu_roll {
                choose_notes(app, q);
            } else {
                choose_regions(app, q);
            }
        } else {
            app.command(ui.ctx(), &l);
        }
    }
    true
}

fn leaves(app: &mut App, ui: &mut egui::Ui, items: &[crate::menus::Item], is_q: bool, cur: u32, fired: &mut Option<String>) {
    for c in items {
        if c.separator {
            ui.separator();
        } else if !c.children.is_empty() {
            ui.menu_button(crate::shown_name(&c.label), |ui| leaves(app, ui, &c.children, is_q, cur, fired));
        } else {
            let on = is_q && groove::value_named(&c.label) == Some(cur);
            let enabled = !is_q || groove::value_named(&c.label).is_some() || crate::menus::enabled(app, &c.label);
            if ui.add_enabled(enabled, egui::Button::selectable(on, c.label.as_str())).clicked() {
                *fired = Some(c.label.clone());
                ui.close();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use lg_core::events::Note;

    fn note(pos: u32) -> Note {
        Note { channel: 0, pitch: 60, velocity: 100, pos, len: 100, muted: false }
    }

    fn midi_region(app: &App) -> (usize, usize) {
        app.project.as_ref().unwrap().tracks.iter().enumerate().find_map(|(t, tr)| tr.regions.iter().position(|g| g.audio.is_none()).map(|r| (t, r))).unwrap()
    }

    #[test]
    fn every_menu_value_is_known() {
        let text = include_str!("../data/context-menus.txt");
        let mut inside = false;
        let mut n = 0;
        for l in text.lines() {
            if l.starts_with("Quantize ▸") {
                inside = true;
                continue;
            }
            if inside && !l.starts_with("    ") {
                inside = false;
            }
            let t = l.trim().trim_start_matches("✓ ");
            if inside && !t.ends_with('▸') && t != "---" && !t.starts_with("Apply") {
                assert!(groove::value_named(t).is_some(), "{t}");
                n += 1;
            }
        }
        assert!(n > 60);
        for k in COMMANDS {
            assert!(groove::value_named(&k["Quantize ".len()..]).is_some(), "{k}");
        }
    }

    #[test]
    fn roll_choice_quantizes_and_dequantize_restores() {
        let mut app = crate::tm::test_app();
        let (t, r) = midi_region(&app);
        if let Some(rg) = app.project.as_mut().map(|p| &mut p.tracks[t].regions[r]) {
            let s = rg.start;
            rg.notes = vec![note(s + 470), note(s + 1000), note(s + 250)];
        }
        app.selected_region = Some((t, r));
        app.bottom = crate::app::Bottom::PianoRoll;
        app.midi.menu_roll = true;
        let q = groove::value_named("1/8 Note").unwrap();
        choose_notes(&mut app, q);
        let rg = &app.project.as_ref().unwrap().tracks[t].regions[r];
        let rel: Vec<u32> = rg.notes.iter().map(|n| n.pos - rg.start).collect();
        assert_eq!(rel, vec![480, 960, 480]);
        dequantize_notes(&mut app);
        let rg = &app.project.as_ref().unwrap().tracks[t].regions[r];
        assert_eq!(rg.notes.iter().map(|n| n.pos - rg.start).collect::<Vec<_>>(), vec![470, 1000, 250]);
        app.undo();
        app.undo();
        let rg = &app.project.as_ref().unwrap().tracks[t].regions[r];
        assert_eq!(rg.notes.iter().map(|n| n.pos - rg.start).collect::<Vec<_>>(), vec![470, 1000, 250]);
        app.redo();
        let rg = &app.project.as_ref().unwrap().tracks[t].regions[r];
        assert_eq!(rg.notes.iter().map(|n| n.pos - rg.start).collect::<Vec<_>>(), vec![480, 960, 480]);
    }

    #[test]
    fn region_quantize_is_live_and_undoable() {
        let mut app = crate::tm::test_app();
        let (t, r) = midi_region(&app);
        let start = app.project.as_ref().unwrap().tracks[t].regions[r].start;
        app.project.as_mut().unwrap().tracks[t].regions[r].notes = vec![note(start + 250)];
        app.selected_region = Some((t, r));
        app.selected_regions = vec![(t, r)].into_iter().collect();
        assert!(command(&mut app, "Quantize 1/8 Note"));
        let rg = app.project.as_ref().unwrap().tracks[t].regions[r].clone();
        assert_eq!(rg.notes[0].pos, start + 250, "stored notes stay");
        assert_eq!(rg.props.apply(&rg.notes[0], rg.start).pos, start + 480, "playback quantized");
        assert!(command(&mut app, "Quantize 1/16 Swing F"));
        let rg = app.project.as_ref().unwrap().tracks[t].regions[r].clone();
        // 250 → the 2nd 1/16 point (240) delayed by 21 % of a step
        assert_eq!(rg.props.apply(&rg.notes[0], rg.start).pos, start + 240 + 50);
        app.undo();
        assert_eq!(app.project.as_ref().unwrap().tracks[t].regions[r].props.quantize, 480);
    }
}
