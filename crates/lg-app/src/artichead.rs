//! The plug-in window header's Articulation pop-up (an instrument track with an Articulation
//! Set): choosing an articulation switches what live playing sounds (the set's output messages
//! go to the instrument) but isn't recorded; articulations switched by MIDI input (keyswitches,
//! controllers) are recorded with the notes played, as Logic's.

use crate::menuscroll::{PopupFit as _, UiFit as _};
use crate::app::App;
use crate::artic::Msg;
use egui::{Align2, Rect, pos2, vec2};
use lg_core::events::Note;
use std::cell::RefCell;
use std::collections::HashSet;

pub const COMMANDS: &[&str] = &[];

thread_local! {
    /// Tracks whose live articulation was chosen in the plug-in header (not recorded).
    static FROM_HEADER: RefCell<HashSet<usize>> = RefCell::new(HashSet::new());
    /// Recorded notes' articulations: track, position, pitch, ID.
    static RECORDED: RefCell<Vec<(usize, u32, u8, u8)>> = const { RefCell::new(Vec::new()) };
}

/// The live articulation was switched by MIDI input: it's recorded from now on.
pub fn from_input(t: usize) {
    FROM_HEADER.with_borrow_mut(|s| s.remove(&t));
}

pub fn from_header(t: usize) -> bool {
    FROM_HEADER.with_borrow(|s| s.contains(&t))
}

/// An articulation chosen in the header: live playing switches (the set's output messages sent to
/// the instrument now).
pub fn choose(app: &mut App, t: usize, id: Option<u8>) {
    let mut sw = app.artic.live.get(&t).cloned().unwrap_or_default();
    sw.current = id;
    app.artic.live.insert(t, sw);
    FROM_HEADER.with_borrow_mut(|s| s.insert(t));
    let Some(id) = id else { return };
    let Some(set) = app.artic.tracks.get(&t) else { return };
    let msgs = set.outputs_for(id);
    if let Ok(mut e) = app.engine.lock() {
        for m in msgs {
            let ch = m.channel.unwrap_or(0) & 15;
            match m.kind {
                Msg::NoteOn => {
                    e.live(t, m.selector, m.start.max(1));
                    e.live(t, m.selector, 0);
                }
                Msg::Controller => e.live_message(t, 0xB0 | ch, m.selector, m.start),
                Msg::Program => e.live_message(t, 0xC0 | ch, m.start, 0),
                _ => {}
            }
        }
    }
}

/// A recorded note: it keeps the articulation MIDI input switched to (not the header's).
pub fn note_recorded(app: &App, t: usize, n: &Note) {
    if from_header(t) {
        return;
    }
    if let Some(id) = app.artic.live.get(&t).and_then(|s| s.current) {
        RECORDED.with_borrow_mut(|v| v.push((t, n.pos, n.pitch, id)));
    }
}

/// After recording: the recorded notes' articulation IDs into the regions that hold them.
pub fn attach_recorded(app: &mut App, t: usize) {
    let list: Vec<(usize, u32, u8, u8)> = RECORDED.with_borrow_mut(std::mem::take);
    let Some(tr) = app.project.as_mut().and_then(|p| p.tracks.get_mut(t)) else { return };
    for (tt, pos, pitch, id) in list.into_iter().filter(|x| x.0 == t) {
        let _ = tt;
        if let Some(r) = tr.regions.iter_mut().find(|r| r.audio.is_none() && pos >= r.start && pos < r.start + r.length.max(1) && r.notes.iter().any(|n| n.pos == pos && n.pitch == pitch)) {
            let rel = pos - r.start;
            if !r.ext.artics.iter().any(|a| a.0 == rel && a.1 == pitch) {
                r.ext.artics.push((rel, pitch, id));
            }
        }
    }
}

/// The header's Articulation pop-up, right of the Settings pop-up (row 1), when the track has a
/// set and there's room before the Side Chain pop-up.
pub fn header_popup(app: &mut App, ui: &mut egui::Ui, setting: Rect, side_chain: Option<Rect>, t: usize) {
    if setting.height() < 16.0 {
        return;
    }
    let Some(set) = app.artic.tracks.get(&t).cloned() else { return };
    if set.artics.is_empty() {
        return;
    }
    let label_w = 76.0;
    let x0 = setting.max.x + 8.0 + label_w;
    let r = Rect::from_min_size(pos2(x0, setting.min.y), vec2(121.0, setting.height()));
    let limit = side_chain.map_or(ui.max_rect().max.x, |s| s.min.x - 84.0);
    if r.max.x > limit {
        return;
    }
    let p = ui.painter().clone();
    p.text(pos2(r.min.x - 6.0, r.center().y), Align2::RIGHT_CENTER, "Articulation:", crate::look::regular(13.0), crate::look::text_dim());
    let cur = app.artic.live.get(&t).and_then(|s| s.current);
    let text = cur.and_then(|id| set.artic(id)).map_or("-".to_string(), |a| a.name.clone());
    let resp = crate::plughead::side_chain_button(ui, r, ui.id().with(("artic-head", t)), &text);
    let mut pick: Option<Option<u8>> = None;
    egui::Popup::menu(&resp).show_fit(|ui| {
        ui.set_min_width(160.0);
        if ui.add(egui::Button::selectable(cur.is_none(), "-")).clicked() {
            pick = Some(None);
            ui.close();
        }
        for a in &set.artics {
            if ui.add(egui::Button::selectable(cur == Some(a.id), format!("{} {}", a.id, a.name))).clicked() {
                pick = Some(Some(a.id));
                ui.close();
            }
        }
    });
    if let Some(id) = pick {
        choose(app, t, id);
    }
}

/// The Articulation pop-up in a laid-out header bar (the keyboard and Studio instruments'
/// windows): "Articulation:" and the live articulation, when the track has a set.
pub fn bar_popup(app: &mut App, bar: &mut egui::Ui, t: usize) {
    let Some(set) = app.artic.tracks.get(&t).cloned() else { return };
    if set.artics.is_empty() {
        return;
    }
    bar.add_space(10.0);
    bar.label(egui::RichText::new("Articulation:").color(crate::look::text_dim()).size(12.0));
    let cur = app.artic.live.get(&t).and_then(|s| s.current);
    let text = cur.and_then(|id| set.artic(id)).map_or("-".to_string(), |a| a.name.clone());
    let mut pick: Option<Option<u8>> = None;
    bar.menu_button_fit(format!("{text} ⌄"), |ui| {
        ui.set_min_width(160.0);
        if ui.add(egui::Button::selectable(cur.is_none(), "-")).clicked() {
            pick = Some(None);
            ui.close();
        }
        for a in &set.artics {
            if ui.add(egui::Button::selectable(cur == Some(a.id), format!("{} {}", a.id, a.name))).clicked() {
                pick = Some(Some(a.id));
                ui.close();
            }
        }
    });
    if let Some(id) = pick {
        choose(app, t, id);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn header_choice_is_not_recorded_input_is() {
        let t = 77;
        FROM_HEADER.with_borrow_mut(|s| s.insert(t));
        assert!(from_header(t));
        from_input(t);
        assert!(!from_header(t));
    }
}
