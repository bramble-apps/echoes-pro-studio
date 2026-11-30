//! Internal MIDI In, the engine side: MIDI a track sends is tapped at one of three points
//! (after its "Record MIDI to Track Here" MIDI effect slot, at its instrument's input, or at its
//! instrument's MIDI output) and handed to the tracks that chose it as their source. A receiving
//! track plays what it gets (record-enabled or input-monitored: its own MIDI effects and
//! instrument) and, while recording, keeps it as notes.
//!
//! No Tracks-area types here: tracks are engine indices, the routes come from the project's
//! settings (intmidiui.rs). Chains (a→b→c) work, one audio block per hop; a route that would
//! close a loop is dropped.

use std::collections::HashMap;

use lg_core::events::Note;
pub use lg_core::trackmix::MidiTap as Tap;
use lg_dsp::midifx::Msg;

/// The Logic menu / command names this file runs (none: it is the inspector's pop-up).
pub const COMMANDS: &[&str] = &["Record MIDI to Track Here", "Internal MIDI In"];

/// One receiving track's source.
#[derive(Clone, Debug, PartialEq)]
pub struct Route {
    pub from: usize,
    pub to: usize,
    pub tap: Tap,
    /// The receiver's MIDI In Channel: 0 all, 1…16 one channel.
    pub channel: u8,
}

/// The MIDI channel (0…15) a message carries.
pub fn channel_of(m: &Msg) -> u8 {
    match *m {
        Msg::On { ch, .. } | Msg::Off { ch, .. } | Msg::Cc { ch, .. } | Msg::Bend { ch, .. } | Msg::Pressure { ch, .. } | Msg::PolyAt { ch, .. } | Msg::Program { ch, .. } => ch,
        Msg::Param { .. } => 0,
    }
}

/// A raw channel message (status, data 1, data 2) as an event; None for system messages.
pub fn msg_from_raw(m: [u8; 3]) -> Option<Msg> {
    let ch = m[0] & 0x0F;
    Some(match m[0] & 0xF0 {
        0x90 if m[2] > 0 => Msg::On { ch, pitch: m[1], vel: m[2] },
        0x90 | 0x80 => Msg::Off { ch, pitch: m[1] },
        0xA0 => Msg::PolyAt { ch, pitch: m[1], val: m[2] },
        0xB0 => Msg::Cc { ch, num: m[1], val: m[2] },
        0xC0 => Msg::Program { ch, num: m[1] },
        0xD0 => Msg::Pressure { ch, val: m[1] },
        0xE0 => Msg::Bend { ch, val: (((m[2] as i32) << 7 | m[1] as i32) - 8192) as i16 },
        _ => return None,
    })
}

/// True when `routes` has no loop (a track that, through its sources, receives itself).
fn acyclic(routes: &[Route]) -> bool {
    // follow each route's source chain; longer than the number of routes: a loop
    routes.iter().all(|r| {
        let mut at = r.from;
        for _ in 0..=routes.len() {
            match routes.iter().find(|x| x.to == at) {
                Some(x) => at = x.from,
                None => return true,
            }
            if at == r.to {
                return false;
            }
        }
        false
    })
}

#[derive(Default)]
pub struct Router {
    routes: Vec<Route>,
    /// Receivers that play what they get (record-enabled or input-monitored), and those
    /// recording it now.
    listening: Vec<usize>,
    recording: Vec<usize>,
    /// Tapped, not yet delivered (the next block): receiver, message, song tick.
    pending: Vec<(usize, Msg, f64)>,
    /// Notes held per (receiver, channel, pitch): start tick and velocity.
    open: HashMap<(usize, u8, u8), (f64, u8)>,
    notes: HashMap<usize, Vec<Note>>,
}

impl Router {
    /// The routes and who listens / records (call each frame: only a change does anything).
    pub fn set(&mut self, mut routes: Vec<Route>, listening: Vec<usize>, recording: Vec<usize>) {
        routes.retain(|r| r.from != r.to);
        while !acyclic(&routes) {
            routes.pop();
        }
        if self.recording.is_empty() && !recording.is_empty() {
            self.open.clear();
            self.notes.clear();
        }
        if routes != self.routes {
            self.routes = routes;
            self.pending.clear();
        }
        self.listening = listening;
        self.recording = recording;
    }

    pub fn routes(&self) -> &[Route] {
        &self.routes
    }

    /// Some receiver takes `tap` of track `from` (so the engine bothers to look).
    pub fn wants(&self, from: usize, tap: Tap) -> bool {
        self.routes.iter().any(|r| r.from == from && r.tap == tap)
    }

    /// `from` sent `msg` at `tick` at point `tap`: queued for each receiver listening to it.
    pub fn tap(&mut self, from: usize, tap: Tap, msg: Msg, tick: f64) {
        for r in &self.routes {
            if r.from == from && r.tap == tap && self.listening.contains(&r.to) && (r.channel == 0 || channel_of(&msg) + 1 == r.channel) {
                self.pending.push((r.to, msg, tick));
                // (a runaway source can't fill the queue)
                if self.pending.len() > 65536 {
                    self.pending.clear();
                }
            }
        }
    }

    /// What was tapped since the last call, for the engine to play on the receivers.
    pub fn drain(&mut self) -> Vec<(usize, Msg, f64)> {
        std::mem::take(&mut self.pending)
    }

    /// The receiver `to` got `msg` at `tick`: kept as a note when it is recording.
    pub fn record(&mut self, to: usize, msg: Msg, tick: f64) {
        if !self.recording.contains(&to) {
            return;
        }
        let at = tick.max(0.0);
        match msg {
            Msg::On { ch, pitch, vel } => {
                self.open.insert((to, ch, pitch), (at, vel));
            }
            Msg::Off { ch, pitch } => {
                if let Some((start, velocity)) = self.open.remove(&(to, ch, pitch)) {
                    self.notes.entry(to).or_default().push(Note { channel: ch, pitch, velocity, pos: start as u32, len: ((at - start) as u32).max(1), muted: false });
                }
            }
            _ => {}
        }
    }

    /// The notes recorded per receiver, held notes ended at `end`; the capture is emptied.
    pub fn take_notes(&mut self, end: f64) -> Vec<(usize, Vec<Note>)> {
        let held: Vec<((usize, u8, u8), (f64, u8))> = self.open.drain().collect();
        for ((to, ch, pitch), (start, velocity)) in held {
            self.notes.entry(to).or_default().push(Note { channel: ch, pitch, velocity, pos: start as u32, len: ((end - start) as u32).max(1), muted: false });
        }
        let mut v: Vec<(usize, Vec<Note>)> = std::mem::take(&mut self.notes).into_iter().collect();
        v.sort_by_key(|x| x.0);
        for (_, n) in &mut v {
            n.sort_by_key(|x| (x.pos, x.pitch));
        }
        v
    }
}

/// One block's start: the MIDI tapped in the last block plays on the receiving tracks (through
/// their MIDI effects, as played keys are) and is recorded there.
pub fn deliver(e: &mut crate::audio::Engine) {
    for (to, msg, tick) in e.imidi.drain() {
        e.imidi.record(to, msg, tick);
        let ch = channel_of(&msg);
        e.live_channel = ch;
        match msg {
            Msg::On { pitch, vel, .. } => e.live(to, pitch, vel.max(1)),
            Msg::Off { pitch, .. } => e.live(to, pitch, 0),
            Msg::Cc { num, val, .. } => e.live_control(to, num, val as u16),
            Msg::Bend { val, .. } => e.live_control(to, 128, (val as i32 + 8192).clamp(0, 16383) as u16),
            Msg::Pressure { val, .. } => e.live_message(to, 0xD0, val, 0),
            Msg::PolyAt { pitch, val, .. } => e.live_message(to, 0xA0, pitch, val),
            Msg::Program { num, .. } => e.live_message(to, 0xC0, num, 0),
            Msg::Param { id, val } => crate::midiparam::apply(e, to, id, val),
        }
    }
}

/// The engine's tick for a tap now.
pub fn now(e: &crate::audio::Engine) -> f64 {
    e.pos
}

#[cfg(test)]
mod tests {
    use super::*;

    fn route(from: usize, to: usize, tap: Tap) -> Route {
        Route { from, to, tap, channel: 0 }
    }

    #[test]
    fn a_tap_reaches_only_listening_receivers_of_that_point() {
        let mut r = Router::default();
        r.set(vec![route(0, 1, Tap::InstrumentInput), route(0, 2, Tap::MidiToTrack)], vec![1, 2], vec![]);
        assert!(r.wants(0, Tap::InstrumentInput) && r.wants(0, Tap::MidiToTrack) && !r.wants(0, Tap::InstrumentOutput));
        r.tap(0, Tap::InstrumentInput, Msg::On { ch: 0, pitch: 60, vel: 100 }, 5.0);
        let got = r.drain();
        assert_eq!(got.len(), 1);
        assert_eq!(got[0].0, 1);
        // not listening (neither armed nor monitored): nothing queued
        r.set(r.routes().to_vec(), vec![], vec![]);
        r.tap(0, Tap::InstrumentInput, Msg::On { ch: 0, pitch: 60, vel: 100 }, 5.0);
        assert!(r.drain().is_empty());
    }

    #[test]
    fn loops_are_dropped() {
        let mut r = Router::default();
        r.set(vec![route(0, 1, Tap::InstrumentInput), route(1, 2, Tap::InstrumentInput), route(2, 0, Tap::InstrumentInput), route(3, 3, Tap::MidiToTrack)], vec![0, 1, 2, 3], vec![]);
        assert_eq!(r.routes().len(), 2);
        assert!(r.routes().iter().all(|x| x.from != x.to));
    }

    #[test]
    fn the_midi_in_channel_picks_one_channel_of_a_multitrack_instrument() {
        let mut r = Router::default();
        r.set(vec![Route { from: 0, to: 1, tap: Tap::InstrumentOutput, channel: 1 }, Route { from: 0, to: 2, tap: Tap::InstrumentOutput, channel: 2 }], vec![1, 2], vec![1, 2]);
        r.tap(0, Tap::InstrumentOutput, Msg::On { ch: 0, pitch: 36, vel: 90 }, 0.0);
        r.tap(0, Tap::InstrumentOutput, Msg::On { ch: 1, pitch: 40, vel: 90 }, 0.0);
        r.tap(0, Tap::InstrumentOutput, Msg::Off { ch: 0, pitch: 36 }, 100.0);
        r.tap(0, Tap::InstrumentOutput, Msg::Off { ch: 1, pitch: 40 }, 200.0);
        for (to, m, t) in r.drain() {
            r.record(to, m, t);
        }
        let n = r.take_notes(1000.0);
        // both tracks recorded in the one pass, each its own channel's notes
        assert_eq!(n.len(), 2);
        assert_eq!((n[0].0, n[0].1[0].pitch, n[0].1[0].len), (1, 36, 100));
        assert_eq!((n[1].0, n[1].1[0].pitch, n[1].1[0].len), (2, 40, 200));
    }

    #[test]
    fn held_notes_end_when_the_take_ends() {
        let mut r = Router::default();
        r.set(vec![route(0, 1, Tap::MidiToTrack)], vec![1], vec![1]);
        r.record(1, Msg::On { ch: 0, pitch: 64, vel: 80 }, 480.0);
        r.record(2, Msg::On { ch: 0, pitch: 65, vel: 80 }, 480.0);
        let n = r.take_notes(960.0);
        assert_eq!(n.len(), 1);
        assert_eq!((n[0].1[0].pos, n[0].1[0].len, n[0].1[0].velocity), (480, 480, 80));
        assert!(r.take_notes(2000.0).is_empty());
    }

    #[test]
    fn raw_messages_become_events() {
        assert_eq!(msg_from_raw([0x91, 60, 100]), Some(Msg::On { ch: 1, pitch: 60, vel: 100 }));
        assert_eq!(msg_from_raw([0x91, 60, 0]), Some(Msg::Off { ch: 1, pitch: 60 }));
        assert_eq!(msg_from_raw([0xE0, 0, 64]), Some(Msg::Bend { ch: 0, val: 0 }));
        assert_eq!(msg_from_raw([0xF8, 0, 0]), None);
    }

    // ---- the engine, without an audio device ----

    use crate::audio::{Engine, PlayTrack};
    use lg_core::regions::MidiFxSlot;

    fn track(notes: Vec<(u32, u32, u8, u8)>) -> PlayTrack {
        PlayTrack { channel: 0, program: 0, notes, audio: Vec::new(), volume: 1.0, pan: 0.0, mute: false, solo: false, eq: None, instrument: None, instrument_floats: Vec::new(), instrument_state: None, inserts: Vec::new(), sends: Vec::new(), auto_volume: Vec::new(), auto_pan: Vec::new() }
    }

    /// Plays `blocks` blocks; the engine's recorded notes per receiver.
    fn play(e: &mut Engine, until: f64) -> Vec<(usize, Vec<Note>)> {
        e.playing = true;
        e.program_changes();
        let mut buf = vec![0f32; 128];
        let mut n = 0;
        while e.pos < until && n < 100_000 {
            e.render(&mut buf);
            n += 1;
        }
        let end = e.pos;
        e.imidi.take_notes(end)
    }

    fn two_tracks(notes: Vec<(u32, u32, u8, u8)>) -> Engine {
        let mut e = Engine::new();
        e.tracks = vec![track(notes), track(Vec::new())];
        e
    }

    #[test]
    fn instrument_input_records_a_senders_regions_on_the_receiver() {
        let mut e = two_tracks(vec![(0, 480, 60, 90), (480, 960, 64, 70)]);
        e.imidi.set(vec![route(0, 1, Tap::InstrumentInput)], vec![1], vec![1]);
        let got = play(&mut e, 1200.0);
        assert_eq!(got.len(), 1);
        assert_eq!(got[0].0, 1);
        let n = &got[0].1;
        assert_eq!(n.iter().map(|x| (x.pitch, x.velocity)).collect::<Vec<_>>(), [(60, 90), (64, 70)]);
        assert!(n[0].pos < 10 && (n[0].len as i64 - 480).abs() < 10, "{n:?}");
        assert!((n[1].pos as i64 - 480).abs() < 10);
    }

    #[test]
    fn the_receiver_hears_the_routed_notes_without_recording() {
        // monitoring: it plays (a voice sounds on track 1) but nothing is kept
        let mut e = two_tracks(vec![(0, 4800, 60, 90)]);
        e.imidi.set(vec![route(0, 1, Tap::InstrumentInput)], vec![1], vec![]);
        e.playing = true;
        e.program_changes();
        let mut buf = vec![0f32; 128];
        for _ in 0..20 {
            e.render(&mut buf);
        }
        assert!(e.voice_pitches(1).contains(&60), "no voice on the receiver");
        assert!(e.imidi.take_notes(10.0).is_empty());
        // neither armed nor monitored: nothing reaches it
        let mut e = two_tracks(vec![(0, 4800, 60, 90)]);
        e.imidi.set(vec![route(0, 1, Tap::InstrumentInput)], vec![], vec![]);
        e.playing = true;
        e.program_changes();
        for _ in 0..20 {
            e.render(&mut buf);
        }
        assert!(e.voice_pitches(1).is_empty());
    }

    fn velocity_fixed(v: f32) -> MidiFxSlot {
        let mut values = lg_dsp::midifx::defaults("Velocity Processor");
        for p in lg_dsp::midifx::params("Velocity Processor") {
            match p.name {
                "Mode" => values[p.id as usize] = 1.0,
                "Value" => values[p.id as usize] = v,
                _ => {}
            }
        }
        MidiFxSlot { name: "Velocity Processor".into(), values, bypass: false }
    }

    #[test]
    fn instrument_input_is_after_the_senders_midi_effects_and_midi_to_track_after_the_slot() {
        let here = || MidiFxSlot { name: lg_dsp::midifx::RECORD_HERE.into(), values: Vec::new(), bypass: false };
        // [Record here][Velocity 40]: MIDI to Track sees the notes before the processor,
        // Instrument Input after it
        for (tap, want) in [(Tap::MidiToTrack, 90), (Tap::InstrumentInput, 40)] {
            let mut e = two_tracks(vec![(0, 480, 60, 90)]);
            e.fx.set(0, &[here(), velocity_fixed(40.0)]);
            e.imidi.set(vec![route(0, 1, tap)], vec![1], vec![1]);
            let got = play(&mut e, 700.0);
            assert_eq!(got.len(), 1, "{tap:?}");
            assert_eq!(got[0].1[0].velocity, want, "{tap:?}");
        }
        // a sender with no Record MIDI to Track Here slot offers nothing to MIDI to Track
        let mut e = two_tracks(vec![(0, 480, 60, 90)]);
        e.fx.set(0, &[velocity_fixed(40.0)]);
        e.imidi.set(vec![route(0, 1, Tap::MidiToTrack)], vec![1], vec![1]);
        assert!(play(&mut e, 700.0).is_empty());
    }

    #[test]
    fn played_keys_on_the_sender_reach_the_receiver_too() {
        let mut e = two_tracks(Vec::new());
        e.imidi.set(vec![route(0, 1, Tap::InstrumentInput)], vec![1], vec![1]);
        e.playing = true;
        e.program_changes();
        e.live(0, 62, 100);
        let mut buf = vec![0f32; 128];
        for _ in 0..4 {
            e.render(&mut buf);
        }
        e.live(0, 62, 0);
        for _ in 0..4 {
            e.render(&mut buf);
        }
        let end = e.pos;
        let n = e.imidi.take_notes(end);
        assert_eq!(n.len(), 1);
        assert_eq!(n[0].1[0].pitch, 62);
    }

    /// A multitrack instrument: sends a note on each of two channels, ending them later.
    struct Multi {
        blocks: usize,
        sent: Vec<[u8; 3]>,
    }
    impl lg_dsp::Plugin for Multi {
        fn params(&self) -> &[lg_dsp::Param] {
            &[]
        }
        fn get(&self, _: u32) -> f32 {
            0.0
        }
        fn set(&mut self, _: u32, _: f32) {}
        fn reset(&mut self) {}
    }
    impl lg_dsp::Instrument for Multi {
        fn note_on(&mut self, _: u8, _: u8) {}
        fn note_off(&mut self, _: u8) {}
        fn render(&mut self, _: &mut [f32], _: &mut [f32]) {
            self.blocks += 1;
            if self.blocks == 2 {
                self.sent.extend([[0x90, 36, 100], [0x91, 40, 90]]);
            }
            if self.blocks == 60 {
                self.sent.extend([[0x80, 36, 0], [0x81, 40, 0]]);
            }
        }
        fn sends_midi(&self) -> bool {
            true
        }
        fn take_midi_out(&mut self, out: &mut Vec<[u8; 3]>) {
            out.append(&mut self.sent);
        }
    }

    #[test]
    fn instrument_output_records_each_channel_on_its_own_track_in_one_pass() {
        let mut e = Engine::new();
        e.tracks = vec![track(Vec::new()), track(Vec::new()), track(Vec::new())];
        e.program_changes();
        e.units[0].instrument = Some(Box::new(Multi { blocks: 0, sent: Vec::new() }));
        e.imidi.set(
            vec![Route { from: 0, to: 1, tap: Tap::InstrumentOutput, channel: 1 }, Route { from: 0, to: 2, tap: Tap::InstrumentOutput, channel: 2 }],
            vec![1, 2],
            vec![1, 2],
        );
        let got = play(&mut e, 400.0);
        assert_eq!(got.len(), 2, "{got:?}");
        assert_eq!((got[0].0, got[0].1[0].pitch, got[0].1[0].channel), (1, 36, 0));
        assert_eq!((got[1].0, got[1].1[0].pitch, got[1].1[0].channel), (2, 40, 1));
        assert!(got[0].1[0].len > 50);
    }
}
