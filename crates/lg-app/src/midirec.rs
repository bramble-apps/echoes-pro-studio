//! Record MIDI to Track Here (Logic's MIDI plug-in slot pop-up): a marker under one MIDI FX slot
//! of a software-instrument strip. While it is set, a MIDI recording on that track keeps what the
//! MIDI plug-ins down to the marked one made of the performance (the Arpeggiator's notes, Chord
//! Trigger's chords …), not the keys played; the plug-ins below the marker still play but are not
//! recorded. The marker shows as two small yellow triangles under its plug-in. Choosing the item on
//! another plug-in moves it below that one; choosing it on the plug-in directly above removes it.
//! Saved with the project (arranging.rs extras, `mfxrec`), undoable.

use crate::app::App;
use egui::{pos2, Color32, Painter, Rect};
use lg_core::events::Note;

pub const COMMANDS: &[&str] = &["Record MIDI to Track Here"];
pub const ITEM: &str = "Record MIDI to Track Here";
const YELLOW: Color32 = Color32::from_rgb(0xf5, 0xc5, 0x18);

/// The marker after choosing Record MIDI to Track Here on slot `k`.
pub fn choose(marker: Option<usize>, k: usize) -> Option<usize> {
    if marker == Some(k) {
        None
    } else {
        Some(k)
    }
}

/// The marker after slot `k` is removed (it stays under the same plug-in; with its plug-in gone,
/// under the one above, or gone).
pub fn after_remove(marker: Option<usize>, k: usize) -> Option<usize> {
    match marker {
        Some(m) if m > k => Some(m - 1),
        Some(m) if m == k => m.checked_sub(1),
        m => m,
    }
}

/// The marked plug-in of track `t` (only while that slot exists).
pub fn marker(app: &App, t: usize) -> Option<usize> {
    let tr = app.project.as_ref()?.tracks.get(t)?;
    tr.extra.midi_rec_here.filter(|k| *k < tr.extra.midi_fx.len())
}

/// Chooses the item on slot `k` of track `t` (one undo step).
pub fn pick(app: &mut App, t: usize, k: usize) {
    let now = marker(app, t);
    let next = choose(now, k);
    app.checkpoint(if next.is_some() { ITEM } else { "Remove Record MIDI to Track Here" });
    if let Some(tr) = app.project.as_mut().and_then(|p| p.tracks.get_mut(t)) {
        tr.extra.midi_rec_here = next;
    }
    app.dirty = true;
}

/// The two small yellow triangles under slot rect `sr`.
pub fn paint(p: &Painter, sr: Rect) {
    let y = sr.max.y + 1.0;
    for x in [sr.center().x - 7.0, sr.center().x + 7.0] {
        p.add(egui::Shape::convex_polygon(vec![pos2(x - 3.5, y - 2.5), pos2(x + 3.5, y - 2.5), pos2(x, y + 2.5)], YELLOW, egui::Stroke::NONE));
    }
}

/// The recorded `notes` of track `t` as the marked chain made them (unchanged without a marker).
pub fn through(app: &App, t: usize, notes: Vec<Note>) -> Vec<Note> {
    let Some(k) = marker(app, t) else { return notes };
    let Some(p) = app.project.as_ref() else { return notes };
    let slots: Vec<(String, Vec<f32>, bool)> = p.tracks[t].extra.midi_fx[..=k].iter().map(|s| (s.name.clone(), s.values.clone(), s.bypass)).collect();
    through_slots(&slots, notes, p.tempo)
}

/// `notes` through `slots` (the plug-ins down to the marker), as played at `bpm`.
pub fn through_slots(slots: &[(String, Vec<f32>, bool)], notes: Vec<Note>, bpm: f64) -> Vec<Note> {
    if notes.is_empty() || slots.iter().all(|s| s.2) {
        return notes;
    }
    let ch = notes[0].channel;
    let from = notes.iter().map(|n| n.pos).min().unwrap_or(0);
    // (a little room after the last release for the plug-ins' last notes)
    let to = notes.iter().map(|n| n.pos + n.len).max().unwrap_or(from) + lg_core::events::PPQ * 4;
    let raw: Vec<(u32, u32, u8, u8)> = notes.iter().filter(|n| !n.muted).map(|n| (n.pos, n.pos + n.len.max(1), n.pitch, n.velocity)).collect();
    lg_dsp::midifx::render_notes(slots, &raw, from, to, bpm).into_iter().map(|(s, e, p, v)| Note { channel: ch, pitch: p, velocity: v, pos: s, len: e.saturating_sub(s).max(1), muted: false }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn choosing_moves_and_removes() {
        assert_eq!(choose(None, 1), Some(1));
        // on a different plug-in: moves below it
        assert_eq!(choose(Some(1), 0), Some(0));
        assert_eq!(choose(Some(0), 2), Some(2));
        // on the plug-in directly above it: removed
        assert_eq!(choose(Some(2), 2), None);
    }

    #[test]
    fn removing_slots_keeps_the_marker_in_place() {
        assert_eq!(after_remove(Some(2), 0), Some(1));
        assert_eq!(after_remove(Some(2), 2), Some(1));
        assert_eq!(after_remove(Some(0), 0), None);
        assert_eq!(after_remove(Some(0), 3), Some(0));
    }

    #[test]
    fn records_the_processed_output_down_to_the_marker() {
        let n = |pos, pitch| Note { channel: 0, pitch, velocity: 100, pos, len: 480, muted: false };
        let notes = vec![n(0, 60), n(960, 62)];
        let tr = |semis: f32| {
            let mut v = lg_dsp::midifx::defaults("Transposer");
            let id = lg_dsp::midifx::params("Transposer").iter().find(|p| p.name == "Transpose").map(|p| p.id as usize).unwrap();
            v[id] = semis;
            ("Transposer".to_string(), v, false)
        };
        // the marker under the first Transposer: +12 recorded, the second's +1 not
        let out = through_slots(&[tr(12.0)], notes.clone(), 120.0);
        let pitches: Vec<u8> = out.iter().map(|n| n.pitch).collect();
        assert_eq!(pitches, vec![72, 74]);
        assert_eq!(out[1].pos, 960);
        // bypassed plug-ins are left out, as in playback
        let mut off = tr(12.0);
        off.2 = true;
        assert_eq!(through_slots(&[off], notes.clone(), 120.0), notes);
    }
}
