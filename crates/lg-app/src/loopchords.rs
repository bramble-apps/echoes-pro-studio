//! Apple Loops and chords. A loop with a key signature is added with Pitch Source Key Signature
//! and shows a Chord icon in the Browser; one without (drums, percussion) is added with Pitch
//! Source Off. The Browser's More ▸ Loop Chords choice (browser.rs, setting "chords") says what
//! an added loop does with its own chords:
//! - Keep Region Chords on Import: the loop follows its region chords;
//! - Replace Global Chords with Region Chords: its chords are pasted on the Chord track where
//!   the loop is dropped, and it follows the Chord track;
//! - Automatic: its chords go on the Chord track when that is empty there, otherwise the loop
//!   follows its region chords (a Session Player loop follows the existing Chord track chords).
//!
//! Pitch Source codes: 0 Off, 1 Key Signature, 2 Region Chords, 3 Chord Track, 4 Project Key.

use crate::app::App;

pub const COMMANDS: &[&str] = &[];

pub const KEEP: &str = "Keep Region Chords on Import";
pub const REPLACE: &str = "Replace Global Chords with Region Chords";
pub const AUTOMATIC: &str = "Automatic";

/// The Pitch Source a loop is added with: Key Signature with a key, Off without.
pub fn default_pitch_source(key: Option<&str>) -> u8 {
    if key.is_some_and(|k| !k.trim().is_empty()) { 1 } else { 0 }
}

/// What Loop Chords does for one added loop.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Plan {
    /// The region's Pitch Source.
    pub pitch_source: u8,
    /// The loop's chords become its region chords.
    pub region_chords: bool,
    /// The loop's chords are put on the Chord track.
    pub to_chord_track: bool,
}

/// The plan for `mode`: whether the loop has chords (a key), the Chord track already has chords
/// where the loop goes, and whether it is a Session Player loop.
pub fn plan(mode: &str, has_chords: bool, track_has_chords: bool, session_player: bool) -> Plan {
    let key_only = Plan { pitch_source: if has_chords { 1 } else { 0 }, region_chords: false, to_chord_track: false };
    if !has_chords {
        return key_only;
    }
    match mode {
        KEEP => Plan { pitch_source: 2, region_chords: true, to_chord_track: false },
        REPLACE => Plan { pitch_source: 3, region_chords: true, to_chord_track: true },
        _ if !track_has_chords => Plan { pitch_source: 3, region_chords: true, to_chord_track: true },
        _ if session_player => Plan { pitch_source: 3, region_chords: false, to_chord_track: false },
        _ => Plan { pitch_source: 2, region_chords: true, to_chord_track: false },
    }
}

/// The loop's chords, one a bar: those its notes spell (MIDI), else the tonic chord of its key.
pub fn loop_chords(notes: &[lg_core::events::Note], start: u32, bar: u32, bars: u32, key: &str, minor: bool) -> Vec<String> {
    use lg_players::chords::Chord;
    let found: Vec<String> = if notes.is_empty() { Vec::new() } else { crate::chordid::midi_chords(notes, start, bar, bars).iter().map(|c| c.name()).collect() };
    if !found.is_empty() {
        return found;
    }
    let root = lg_core::timeline::root_of(key).unwrap_or(0) as u8;
    let c = if minor { Chord::minor(root) } else { Chord::major(root) };
    vec![c.name(); bars.max(1) as usize]
}

/// A loop was added as region `r` of track `t` (browser.rs `place`): its Pitch Source and, with a
/// key, what Loop Chords says.
pub fn on_added(app: &mut App, t: usize, r: usize, key: Option<&str>, minor: bool, is_loop: bool) {
    if !is_loop {
        return;
    }
    let Some(rg) = app.project.as_ref().and_then(|p| p.tracks.get(t)?.regions.get(r)).cloned() else { return };
    let has = default_pitch_source(key) == 1;
    let mode = app.br.saved.settings.get("chords").cloned().unwrap_or_else(|| AUTOMATIC.into());
    let session = app.project.as_ref().and_then(|p| p.tracks.get(t)).is_some_and(|tr| tr.kind == lg_core::TrackKind::Drummer);
    let bar = app.bar_ticks().max(1);
    let end = rg.start + rg.length;
    let occupied = app.project.as_ref().is_some_and(|p| p.global.chords.iter().any(|c| c.0 < end && c.0 + c.1 > rg.start));
    let pl = plan(&mode, has, occupied, session);
    if let Some(x) = app.project.as_mut().and_then(|p| p.tracks.get_mut(t)?.regions.get_mut(r)) {
        x.props.pitch_source = pl.pitch_source;
    }
    if !has || !(pl.region_chords || pl.to_chord_track) {
        return;
    }
    let bars = rg.length.div_ceil(bar).max(1);
    let names = loop_chords(&rg.notes, rg.start, bar, bars, key.unwrap_or("C"), minor);
    if pl.region_chords {
        app.spx.region_chords.insert((t, r), (true, names.join(" ")));
    }
    if pl.to_chord_track {
        crate::chordtrk::edit(app, "Loop Chords", |c| {
            for (i, n) in names.iter().enumerate() {
                c.insert(rg.start + i as u32 * bar, bar, n);
            }
        });
    }
}

/// The Chord icon after a loop's name in the Browser (loops with a key signature).
pub fn paint_icon(p: &egui::Painter, key: Option<&str>, kind_is_loop: bool, at: egui::Pos2) {
    if kind_is_loop && default_pitch_source(key) == 1 {
        crate::glyphs::paint(p, egui::Rect::from_center_size(at, egui::vec2(14.0, 14.0)), crate::glyphs::ph::MUSIC_NOTES, 11.0, crate::look::text_dim());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_pick_the_default_pitch_source() {
        assert_eq!(default_pitch_source(Some("A")), 1);
        assert_eq!(default_pitch_source(None), 0);
    }

    #[test]
    fn loop_chords_choices() {
        // Keep: follows its own region chords
        assert_eq!(plan(KEEP, true, true, false), Plan { pitch_source: 2, region_chords: true, to_chord_track: false });
        // Replace: pasted on the Chord track, which it follows
        assert_eq!(plan(REPLACE, true, true, false), Plan { pitch_source: 3, region_chords: true, to_chord_track: true });
        // Automatic: an empty Chord track gets the chords, an occupied one does not
        assert!(plan(AUTOMATIC, true, false, false).to_chord_track);
        assert_eq!(plan(AUTOMATIC, true, true, false), Plan { pitch_source: 2, region_chords: true, to_chord_track: false });
        // a Session Player loop follows the existing Chord track chords
        assert_eq!(plan(AUTOMATIC, true, true, true), Plan { pitch_source: 3, region_chords: false, to_chord_track: false });
        // no key: Off, nothing else
        assert_eq!(plan(REPLACE, false, true, false).pitch_source, 0);
    }

    #[test]
    fn chords_of_a_loop() {
        let n = |pos, pitch| lg_core::events::Note { channel: 0, pos, len: 960, pitch, velocity: 90, muted: false };
        let notes = vec![n(0, 57), n(0, 60), n(0, 64), n(3840, 53), n(3840, 57), n(3840, 60)];
        assert_eq!(loop_chords(&notes, 0, 3840, 2, "A", true), ["Am", "F"]);
        assert_eq!(loop_chords(&[], 0, 3840, 2, "G", false), ["G", "G"]);
    }
}
