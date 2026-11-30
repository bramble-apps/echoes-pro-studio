//! Convert to Pattern Region: Logic converts best from MIDI regions up to 4 bars of 4/4 with
//! events at least a 1/16 note apart (a pattern has at most 64 sixteenth steps, one event per
//! step and row). Converting a region that goes beyond that says what is lost.

use lg_core::events::Note;

pub const COMMANDS: &[&str] = &[];

const SIXTEENTH: u32 = 240;
/// 64 steps of a 1/16 note: 4 bars of 4/4.
const BEST_LEN: u32 = 64 * SIXTEENTH;

pub const NOTICE: &str = "Best conversion: MIDI regions up to 4 bars of 4/4 with events at least a 1/16 note apart";

/// Whether converting these notes (positions from the region's start) over `len` ticks loses
/// something: longer than 4 bars of 4/4, or notes of one pitch closer than a 1/16 note.
pub fn lossy(notes: &[Note], len: u32) -> bool {
    if len > BEST_LEN || notes.iter().any(|n| n.pos >= BEST_LEN) {
        return true;
    }
    let mut by: Vec<(u8, u32)> = notes.iter().map(|n| (n.pitch, n.pos)).collect();
    by.sort_unstable();
    by.windows(2).any(|w| w[0].0 == w[1].0 && w[1].1 - w[0].1 < SIXTEENTH)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn note(pitch: u8, pos: u32) -> Note {
        Note { channel: 0, pitch, velocity: 90, pos, len: 100, muted: false }
    }

    #[test]
    fn long_regions_and_close_events_are_lossy() {
        assert!(!lossy(&[note(60, 0), note(60, 240), note(62, 100)], 3840));
        assert!(lossy(&[note(60, 0), note(60, 100)], 3840), "closer than a 1/16");
        assert!(lossy(&[note(60, 0)], 5 * 3840), "five bars");
        assert!(!lossy(&[note(60, 0)], 4 * 3840), "four bars");
        assert!(!lossy(&[], 3840));
    }
}
