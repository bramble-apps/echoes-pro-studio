//! Recording several MIDI devices at once to separate tracks (Logic's "Record multiple MIDI
//! devices to multiple tracks"): with more than one software instrument (or external MIDI)
//! track record-enabled, each note goes to the record-enabled tracks whose Track inspector MIDI
//! Input (the port) and MIDI In Channel accept it; each of them plays it and records it into its
//! own region. A note no record-enabled track accepts is lost. With one track record-enabled
//! everything goes to it, as before (live.rs).

use std::collections::HashMap;
use std::sync::Mutex;

use lg_core::events::Note;
use lg_core::TrackKind;

use crate::app::App;

/// Notes recorded on the tracks other than the session's own MIDI track, and the notes held
/// (track, pitch) → (start, velocity).
#[derive(Default)]
struct Rec {
    notes: HashMap<usize, Vec<Note>>,
    held: HashMap<(usize, u8), (f64, u8)>,
}

static REC: Mutex<Option<Rec>> = Mutex::new(None);

fn with<R>(f: impl FnOnce(&mut Rec) -> R) -> R {
    let mut g = REC.lock().unwrap_or_else(|e| e.into_inner());
    f(g.get_or_insert_with(Rec::default))
}

/// The record-enabled MIDI tracks (instrument, external MIDI), in order.
pub fn armed_midi(app: &App) -> Vec<usize> {
    let Some(p) = app.project.as_ref() else { return Vec::new() };
    let mut v: Vec<usize> = app.armed.iter().copied().filter(|&t| p.tracks.get(t).is_some_and(|x| x.kind == TrackKind::Instrument)).collect();
    v.sort_unstable();
    v
}

/// Does track `t` take MIDI from input `port` on channel `ch` (0-15)?
pub fn accepts(app: &App, t: usize, port: usize, ch: u8) -> bool {
    let Some(set) = crate::tm::set(app, t) else { return false };
    if set.midi.internal_in.is_some() && !set.midi.record_both {
        return false;
    }
    crate::intmidiui::input_accepts(&set.midi.input, port, &app.live.input_names) && (set.midi.in_channel == 0 || set.midi.in_channel == ch + 1)
}

/// The tracks a live note goes to: None with fewer than two record-enabled MIDI tracks (the
/// usual single-track path); else those that accept it (empty: it's lost).
pub fn targets(app: &App, port: usize, ch: u8) -> Option<Vec<usize>> {
    let armed = armed_midi(app);
    (armed.len() >= 2).then(|| armed.into_iter().filter(|&t| accepts(app, t, port, ch)).collect())
}

/// A note on / off at `pos` for track `t` that isn't the session's own MIDI track: recorded
/// into its own region when recording.
pub fn note(app: &App, t: usize, pitch: u8, velocity: u8, pos: f64) {
    if !app.recording() {
        return;
    }
    with(|r| {
        if velocity > 0 {
            r.held.insert((t, pitch), (pos, velocity));
        } else if let Some((start, vel)) = r.held.remove(&(t, pitch)) {
            let len = (pos - start).max(30.0) as u32;
            r.notes.entry(t).or_default().push(Note { channel: 0, pitch, velocity: vel, pos: start.max(0.0) as u32, len, muted: false });
        }
    });
}

/// Recording ends: each track's notes (for the session's placing, as routed notes are).
pub fn take(end: f64) -> Vec<(usize, Vec<Note>)> {
    with(|r| {
        for ((t, pitch), (start, vel)) in r.held.drain() {
            r.notes.entry(t).or_default().push(Note { channel: 0, pitch, velocity: vel, pos: start.max(0.0) as u32, len: (end - start).max(30.0) as u32, muted: false });
        }
        let mut v: Vec<(usize, Vec<Note>)> = r.notes.drain().filter(|x| !x.1.is_empty()).collect();
        for x in &mut v {
            x.1.sort_by_key(|n| n.pos);
        }
        v.sort_by_key(|x| x.0);
        v
    })
}

/// Forget what was recorded (a new recording starts).
pub fn clear() {
    with(|r| {
        r.notes.clear();
        r.held.clear();
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn notes_go_to_the_tracks_whose_input_and_channel_match() {
        let mut app = crate::tm::test_app();
        let p = app.project.as_mut().unwrap();
        p.tracks.truncate(0);
        for i in 0..3 {
            p.tracks.push(lg_core::Track::new(&format!("Inst {i}"), TrackKind::Instrument));
        }
        app.live.input_names = vec!["Keys".into(), "Pads".into()];
        crate::tm::set_mut(&mut app, 0).unwrap().midi.input = "Keys".into();
        crate::tm::set_mut(&mut app, 1).unwrap().midi.input = "Pads".into();
        crate::tm::set_mut(&mut app, 2).unwrap().midi.in_channel = 10;
        // one track armed: the usual path
        app.armed.insert(0);
        assert_eq!(targets(&app, 1, 0), None);
        app.armed.insert(1);
        app.armed.insert(2);
        assert_eq!(targets(&app, 0, 0), Some(vec![0]));
        assert_eq!(targets(&app, 1, 0), Some(vec![1]));
        // channel 10 from either: also the third track
        assert_eq!(targets(&app, 1, 9), Some(vec![1, 2]));
        // the third alone listens to channel 10 of any input; nothing on another input's channel 2: lost
        crate::tm::set_mut(&mut app, 0).unwrap().midi.in_channel = 1;
        assert_eq!(targets(&app, 0, 1), Some(vec![]));
        clear();
        with(|r| {
            r.held.insert((1, 60), (0.0, 90));
        });
        let v = take(960.0);
        assert_eq!(v.len(), 1);
        assert_eq!((v[0].0, v[0].1[0].len), (1, 960));
    }
}
