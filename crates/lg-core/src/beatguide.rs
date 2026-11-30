//! Set Beats by Guide Region(s) (Logic's automatic beat mapping): the guide regions' events
//! (MIDI note starts, audio transients) are mapped to successive beats of the Note Value, by a
//! tempo change at each. Two algorithms:
//! - Use exactly all existing events: every event is a beat (the i-th event the i-th beat);
//! - Tolerate missing or additional events: only events near where the next beat is expected are
//!   used (the tempo-relevant ones); extra events between beats are ignored and a missing beat
//!   leaves a gap the tempo bridges.
//!
//! "Lock SMPTE Position" of the project's audio regions can be applied first, so audio keeps its
//! time position when the mapping changes the tempo.

use crate::events::PPQ;
use crate::project::Project;
use crate::timeline::{self, Map};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Algorithm {
    /// Tolerate missing or additional events.
    Tolerant,
    /// Use exactly all existing events.
    Exact,
}

pub const ALGORITHMS: [(Algorithm, &str); 2] = [(Algorithm::Tolerant, "Tolerate missing or additional events"), (Algorithm::Exact, "Use exactly all existing events")];

/// The dialog's Note Value pop-up: name and length in ticks.
pub const NOTE_VALUES: [(&str, u32); 6] = [("1/1", PPQ * 4), ("1/2", PPQ * 2), ("1/4", PPQ), ("1/8", PPQ / 2), ("1/16", PPQ / 4), ("1/32", PPQ / 8)];

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Guide {
    /// Ticks of one beat of the mapping (the Note Value).
    pub step: u32,
    pub algorithm: Algorithm,
    /// Lock SMPTE Position on the project's audio regions before mapping.
    pub lock_audio: bool,
}

impl Default for Guide {
    fn default() -> Self {
        Guide { step: PPQ, algorithm: Algorithm::Tolerant, lock_audio: false }
    }
}

/// Maps the guide events (ticks in the current map, any order) to beats; returns how many events
/// became beats.
pub fn set_beats(p: &mut Project, events: &[u32], g: &Guide) -> usize {
    let mut ev: Vec<u32> = events.to_vec();
    ev.sort_unstable();
    ev.dedup_by(|a, b| a.abs_diff(*b) < 30);
    if ev.is_empty() {
        return 0;
    }
    if g.lock_audio {
        for r in p.tracks.iter_mut().flat_map(|t| t.regions.iter_mut()).filter(|r| r.audio.is_some()) {
            r.props.locked = true;
        }
    }
    match g.algorithm {
        Algorithm::Exact => timeline::beats_from_notes(p, &ev, g.step),
        Algorithm::Tolerant => tolerant(p, &ev, g.step.max(1)),
    }
}

fn tolerant(p: &mut Project, ev: &[u32], step: u32) -> usize {
    let old = Map::of(p);
    let first = ev[0];
    let mut prev = (((first as f64 / step as f64).round() as u32) * step, old.secs_at(first as f64));
    // seconds per tick as the music is going now
    let mut spt = 60.0 / (old.bpm_at(first as f64).max(1.0) * PPQ as f64);
    let mut n = 1;
    if prev.0 > 0 && !timeline::beat_map(p, prev.0, prev.1) {
        return 0;
    }
    for &t in &ev[1..] {
        let s = old.secs_at(t as f64);
        let pred = prev.0 as f64 + (s - prev.1) / spt;
        let slot = ((pred / step as f64).round() as u32) * step;
        // an additional event: not near where a beat is expected
        if (pred - slot as f64).abs() > step as f64 * 0.35 || slot <= prev.0 {
            continue;
        }
        if !timeline::beat_map(p, slot, s) {
            break;
        }
        // the new tempo estimate: half old, half what this gap showed
        spt = (spt + (s - prev.1) / (slot - prev.0) as f64) / 2.0;
        prev = (slot, s);
        n += 1;
    }
    timeline::retime(p, &old);
    n
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::events::Note;

    fn proj() -> Project {
        Project { tempo: 120.0, signature: (4, 4), tempo_map: vec![(0, 120.0)], ..Default::default() }
    }

    fn with_notes(ticks: &[u32]) -> Project {
        let mut p = proj();
        let mut t = crate::Track::new("K", crate::TrackKind::Instrument);
        let notes: Vec<Note> = ticks.iter().map(|&pos| Note { channel: 0, pitch: 60, velocity: 90, pos, len: 100, muted: false }).collect();
        t.regions.push(crate::Region { name: "g".into(), start: 0, length: 7680, notes, audio: None, muted: false, source: None, origin: None, props: Default::default(), ext: Default::default() });
        p.tracks.push(t);
        p
    }

    #[test]
    fn exact_uses_every_event_as_a_beat() {
        // an extra event (a grace note) among four played beats
        let ticks = [960, 1900, 2020, 2900, 3860];
        let mut p = with_notes(&ticks);
        let n = set_beats(&mut p, &ticks, &Guide { algorithm: Algorithm::Exact, ..Default::default() });
        assert_eq!(n, 5);
        let now: Vec<u32> = p.tracks[0].regions[0].notes.iter().map(|n| n.pos).collect();
        assert_eq!(now, vec![960, 1920, 2880, 3840, 4800]);
    }

    #[test]
    fn tolerant_skips_extra_events() {
        let ticks = [960, 1900, 2020, 2900, 3860];
        let mut p = with_notes(&ticks);
        let n = set_beats(&mut p, &ticks, &Guide::default());
        // the event 120 ticks after the second beat is not a beat
        assert_eq!(n, 4);
        let now: Vec<u32> = p.tracks[0].regions[0].notes.iter().map(|n| n.pos).collect();
        assert_eq!((now[0], now[1], now[3], now[4]), (960, 1920, 2880, 3840));
        assert!(now[2] > 1920 && now[2] < 2300, "the extra event stays between beats: {now:?}");
    }

    #[test]
    fn tolerant_bridges_a_missing_beat() {
        // the third beat was not played
        let ticks = [960, 1920, 3840];
        let mut p = with_notes(&ticks);
        let n = set_beats(&mut p, &ticks, &Guide::default());
        assert_eq!(n, 3);
        let now: Vec<u32> = p.tracks[0].regions[0].notes.iter().map(|n| n.pos).collect();
        assert_eq!(now, vec![960, 1920, 3840]);
    }

    #[test]
    fn audio_regions_lock_before_mapping() {
        let mut p = with_notes(&[960, 1900, 2900]);
        let mut t = crate::Track::new("A", crate::TrackKind::Audio);
        t.regions.push(crate::Region { name: "a".into(), start: 960, length: 1920, notes: Vec::new(), audio: Some(crate::project::AudioRef { file: "x.wav".into(), seconds: 2.0 }), muted: false, source: None, origin: None, props: Default::default(), ext: Default::default() });
        p.tracks.push(t);
        let secs = Map::of(&p).secs_at(960.0);
        set_beats(&mut p, &[960, 1900, 2900], &Guide { lock_audio: true, ..Default::default() });
        assert!(p.tracks[1].regions[0].props.locked && !p.tracks[0].regions[0].props.locked);
        assert!((Map::of(&p).secs_at(p.tracks[1].regions[0].start as f64) - secs).abs() < 0.003);
    }
}
