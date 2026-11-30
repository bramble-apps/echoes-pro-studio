//! Test packages for the Mac: projects made in Studio and saved as Logic projects from scratch
//! (lg-core newproj.rs). `cargo run -p lg-core --example new_projects -- <out dir>`
//!
//! S01 an empty new project; S02 tempo 96, D minor, one 4-bar MIDI region "Scratch" of 8 notes;
//! W01 two software-instrument tracks ("Keys", "Pad"); W02 a software-instrument and an audio
//! track ("Keys", "Vocal").

use lg_core::events::Note;
use lg_core::{Project, Region, Track, TrackKind};

fn track(name: &str, kind: TrackKind, row: u32) -> Track {
    Track { name: name.into(), kind, channel: 0, row, regions: Vec::new(), volume_db: 0.0, pan: 0.0, mute: false, solo: false, plugins: Vec::new(), automation: Vec::new(), extra: Default::default() }
}

fn new_project() -> Project {
    Project { name: "Untitled".into(), tempo: 120.0, tempo_map: vec![(0, 120.0)], signature: (4, 4), key: "C major".into(), sample_rate: 48000, tracks: vec![track("Deluxe Classic", TrackKind::Instrument, 1)], ..Default::default() }
}

fn main() {
    let out = std::path::PathBuf::from(std::env::args().nth(1).unwrap_or_else(|| "new-projects".into()));
    std::fs::create_dir_all(&out).unwrap();
    let mut s02 = new_project();
    s02.tempo = 96.0;
    s02.tempo_map = vec![(0, 96.0)];
    s02.key = "D minor".into();
    // D minor up and down, a half note apart (bars 1-4)
    let notes: Vec<Note> = [62u8, 64, 65, 67, 69, 67, 65, 64].iter().enumerate().map(|(i, &pitch)| Note { channel: 0, pitch, velocity: 96, pos: i as u32 * 1920, len: 1800, muted: false }).collect();
    s02.tracks[0].regions.push(Region { name: "Scratch".into(), start: 0, length: 4 * 3840, notes, audio: None, muted: false, source: None, origin: None, props: Default::default(), ext: Default::default() });
    let mut w01 = new_project();
    w01.tracks = vec![track("Keys", TrackKind::Instrument, 1), track("Pad", TrackKind::Instrument, 2)];
    let mut w02 = new_project();
    w02.tracks = vec![track("Keys", TrackKind::Instrument, 1), track("Vocal", TrackKind::Audio, 2)];
    for (name, p) in [("S01-new-empty", new_project()), ("S02-v4-new-96-Dminor-Scratch", s02), ("W01-new-two-instrument-tracks", w01), ("W02-new-instrument-and-audio-track", w02)] {
        let dest = out.join(format!("{name}.logicx"));
        let _ = std::fs::remove_dir_all(&dest);
        let (saved, _) = lg_core::newproj::save_new(&p, &dest, false).expect("saved");
        let back = lg_core::open(&dest).expect("reads back");
        let data = std::fs::read(dest.join("Alternatives/000/ProjectData")).unwrap();
        let walked = lg_core::chunks::walk(&data).map(|c| c.len()).unwrap_or(0);
        println!(
            "{name}: {} chunks to EOF, {} track(s) {:?}, tempo {}, key {}, regions {:?}; left out {:?} {:?}",
            walked,
            back.tracks.len(),
            back.tracks.iter().map(|t| (t.name.as_str(), t.kind)).collect::<Vec<_>>(),
            back.tempo,
            back.key,
            back.tracks.iter().flat_map(|t| t.regions.iter().map(|r| (r.name.as_str(), r.notes.len()))).collect::<Vec<_>>(),
            saved.left_out,
            saved.unsaved
        );
    }
}
