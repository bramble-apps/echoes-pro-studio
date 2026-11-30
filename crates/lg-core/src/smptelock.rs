//! Lock SMPTE Position for regions and events: a locked region or event keeps its absolute time
//! (seconds from bar 1) when the tempo changes, so its bar position moves instead. The times are
//! taken when the lock is set (`note`), then the positions follow every new tempo map
//! (`relock`). Both work on data kept in the project, so undo / redo and reloading agree.

use crate::project::{Project, Region};
use crate::timeline::Map;

/// The absolute tick of a lock key (ticks from the region start, status, number).
fn abs(rg: &Region, k: (u32, u8, u8)) -> u32 {
    rg.start + k.0
}

/// Takes the times of new locks (and forgets old ones) under `map`, the tempo map the project
/// has now. Locked items that were moved by hand since get their new time.
pub fn note(p: &mut Project, map: &Map) {
    for rg in p.tracks.iter_mut().flat_map(|t| t.regions.iter_mut()) {
        rg.ext.lock_at = match rg.ext.lock_at {
            _ if !rg.props.locked => None,
            Some((t, s)) if t == rg.start => Some((t, s)),
            _ => Some((rg.start, map.secs_at(rg.start as f64))),
        };
        let keys = rg.ext.locked.clone();
        rg.ext.lock_secs.retain(|(k, _)| keys.contains(k));
        for k in keys {
            if !rg.ext.lock_secs.iter().any(|x| x.0 == k) {
                let s = map.secs_at(abs(rg, k) as f64);
                rg.ext.lock_secs.push((k, s));
            }
        }
    }
}

/// After a tempo change: locked regions and events back at their times. Returns whether
/// anything moved.
pub fn relock(p: &mut Project, map: &Map) -> bool {
    let tick = |s: f64| map.tick_at(s).round().max(0.0) as u32;
    let mut moved = false;
    for rg in p.tracks.iter_mut().flat_map(|t| t.regions.iter_mut()) {
        // the region first (its locked events keep their own times inside it)
        if let (true, Some((t0, s))) = (rg.props.locked, rg.ext.lock_at) {
            if t0 == rg.start {
                let at = tick(s);
                if at != rg.start {
                    // its events move with it; locked ones are put back at their own
                    // times below (their keys are relative to the region start)
                    crate::regions::shift(rg, at as i64 - rg.start as i64);
                    rg.ext.lock_at = Some((rg.start, s));
                    moved = true;
                }
            }
        }
        let start = rg.start;
        let entries = rg.ext.lock_secs.clone();
        for (k, s) in entries {
            let want = tick(s).max(start);
            let old = start + k.0;
            if want == old {
                continue;
            }
            let rel = want - start;
            let hit = if k.1 == 0x90 {
                rg.notes.iter_mut().find(|n| n.pitch == k.2 && n.pos == old).map(|n| n.pos = want).is_some()
            } else if k.1 == 0xF0 {
                rg.ext.sysex.iter_mut().find(|e| e.0 == k.0).map(|e| e.0 = rel).is_some()
            } else {
                rg.ext.events.iter_mut().find(|e| e.pos == k.0 && e.kind & 0xF0 == k.1 && e.number == k.2).map(|e| e.pos = rel).is_some()
            };
            if hit {
                let nk = (rel, k.1, k.2);
                for x in rg.ext.locked.iter_mut().filter(|x| **x == k) {
                    *x = nk;
                }
                for x in rg.ext.lock_secs.iter_mut().filter(|x| x.0 == k) {
                    x.0 = nk;
                }
                moved = true;
            }
        }
    }
    moved
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::events::{Control, Note};

    fn proj() -> Project {
        let mut p = Project { tempo: 120.0, signature: (4, 4), tempo_map: vec![(0, 120.0)], ..Default::default() };
        let mut t = crate::Track::new("K", crate::TrackKind::Instrument);
        let notes = vec![Note { channel: 0, pitch: 60, velocity: 90, pos: 3840, len: 100, muted: false }, Note { channel: 0, pitch: 62, velocity: 90, pos: 5760, len: 100, muted: false }];
        let mut rg = crate::Region { name: "r".into(), start: 3840, length: 7680, notes, audio: None, muted: false, source: None, origin: None, props: Default::default(), ext: Default::default() };
        rg.ext.events.push(Control { kind: 0xB0, channel: 0, pos: 960, number: 7, value: 100 });
        t.regions.push(rg);
        p.tracks.push(t);
        p
    }

    fn halve_tempo(p: &mut Project) {
        p.tempo = 60.0;
        p.tempo_map = vec![(0, 60.0)];
    }

    #[test]
    fn a_locked_region_keeps_its_time_when_the_tempo_changes() {
        let mut p = proj();
        p.tracks[0].regions[0].props.locked = true;
        { let m = Map::of(&p); note(&mut p, &m) };
        let secs = Map::of(&p).secs_at(3840.0);
        halve_tempo(&mut p);
        assert!({ let m = Map::of(&p); relock(&mut p, &m) });
        let rg = &p.tracks[0].regions[0];
        assert_eq!(rg.start, 1920, "half the tempo: half the bar position");
        assert!((Map::of(&p).secs_at(rg.start as f64) - secs).abs() < 1e-6);
        assert_eq!(rg.notes[0].pos, 1920, "its notes move with it");
        // a second pass changes nothing (undo / redo restore both)
        assert!(!{ let m = Map::of(&p); relock(&mut p, &m) });
    }

    #[test]
    fn locked_events_keep_their_time_and_others_follow_the_bars() {
        let mut p = proj();
        p.tracks[0].regions[0].start = 0;
        p.tracks[0].regions[0].ext.locked = vec![(5760, 0x90, 62), (960, 0xB0, 7)];
        { let m = Map::of(&p); note(&mut p, &m) };
        halve_tempo(&mut p);
        { let m = Map::of(&p); relock(&mut p, &m) };
        let rg = &p.tracks[0].regions[0];
        assert_eq!(rg.notes[0].pos, 3840, "unlocked note stays on its bar");
        assert_eq!(rg.notes[1].pos, 2880, "locked note keeps its time");
        assert_eq!(rg.ext.events[0].pos, 480);
        assert!(rg.ext.locked.contains(&(2880, 0x90, 62)) && rg.ext.locked.contains(&(480, 0xB0, 7)), "the lock goes with the event");
    }

    #[test]
    fn unlocking_forgets_the_time_and_a_moved_lock_takes_the_new_one() {
        let mut p = proj();
        p.tracks[0].regions[0].props.locked = true;
        { let m = Map::of(&p); note(&mut p, &m) };
        crate::regions::shift(&mut p.tracks[0].regions[0], 960);
        { let m = Map::of(&p); note(&mut p, &m) };
        assert_eq!(p.tracks[0].regions[0].ext.lock_at.map(|x| x.0), Some(4800));
        p.tracks[0].regions[0].props.locked = false;
        { let m = Map::of(&p); note(&mut p, &m) };
        assert!(p.tracks[0].regions[0].ext.lock_at.is_none());
        halve_tempo(&mut p);
        assert!(!{ let m = Map::of(&p); relock(&mut p, &m) });
    }
}
