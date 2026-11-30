//! R8 Flex and take-folder test packages for the Mac (W58-W61): a Logic-13 sample with one edit
//! made by Studio. `cargo run -p lg-core --example flex_takes -- <sample-files dir> <out dir> [names]`;
//! writes the packages and ECHOES-FLEX.md (one line per package: what to check).

use lg_core::{flexrec, Project};
use std::path::Path;

fn copy_sample(src: &Path, dest: &Path) {
    let _ = std::fs::remove_dir_all(dest);
    lg_core::package::copy_dir(src, dest).unwrap();
    for alt in ["000", "001"] {
        let _ = std::fs::remove_dir_all(dest.join(format!("Alternatives/{alt}/Project File Backups")));
        let _ = std::fs::remove_file(dest.join(format!("Alternatives/{alt}/WindowImage.jpg")));
    }
    let stem = dest.file_stem().unwrap().to_string_lossy().into_owned();
    lg_core::package::rename(dest, 0, &stem).unwrap();
}

type Edit = Box<dyn Fn(&mut Project, &[u8])>;

/// 120 BPM, 48 kHz: ticks per sample x 65536.
const PER_SAMPLE: f64 = 65536.0 / 25.0;

fn main() {
    let mut a = std::env::args().skip(1);
    let samples = std::path::PathBuf::from(a.next().expect("sample-files dir"));
    let out = std::path::PathBuf::from(a.next().unwrap_or_else(|| "flex".into()));
    std::fs::create_dir_all(&out).unwrap();
    let n58 = samples.join("N58-two-takes-recorded.logicx/Media/Audio Files");
    let n58b = n58.clone();
    let list: Vec<(&str, &str, &str, Edit)> = vec![
        ("W58-take-folder-two-takes", "N02-new-audio-track", "N02 with a take folder made by Studio on Audio 1 from bar 1: Take 1 and Take 2 on N58's two recordings (the same .aif files, copied into Media/Audio Files; windows from 2.0 s into each file, 243325 / 246325 samples as N58), Take 2 playing on the top lane; Studio's own sequence ids (the folder 0x280000, not Logic's 0x640000). Does the folder show 'Audio 1' with two lanes (Take 2 on top, playing); do both takes play their recordings; any alert or missing-file prompt?", Box::new(move |p, _| {
            use lg_core::takerec::{aiff_format, NewFolder, TakeAudio};
            let mut takes = Vec::new();
            for (k, len) in [(1, 243325), (2, 246325)] {
                let name = format!("N58-two-takes-recorded_1 #0{k}.aif");
                let (frames, rate, channels, bits, data_at) = aiff_format(&std::fs::read(n58b.join(&name)).unwrap()).unwrap();
                takes.push(TakeAudio { file_name: name, frames, rate, channels, bits, data_at, offset: 96000, length: len });
            }
            p.take_recs.new = vec![NewFolder { track_name: "Audio 1".into(), seq: (0x40000, 2), row: 0x5c, start: 34560, takes, ids: None }];
        })),
        ("W59-comp-take1-to-bar2-then-take2", "N58-two-takes-recorded", "N58 (take folder, Take 1 and Take 2) with a comp written by Studio: Take 1 from the folder start to bar 2 (3840 ticks = 2.0 s), Take 2 for the rest (N59 had a short Take 2 lead-in, Take 1 to about 2.5 s, Take 2 after). Folder open: does the header read 'Audio 1: Comp A'; are Take 1 bright up to bar 2 and Take 2 after it; does playback switch at bar 2 (with a short crossfade); any alert?", Box::new(|p, _| {
            use lg_core::takerec::Section;
            let f = &mut p.take_recs.folders[0];
            // (lane order: Take 2 on top)
            f.comp = vec![Section { take: 1, start: 0, end: 3840 }, Section { take: 0, start: 3840, end: 9853 }];
        })),
        ("W60a-flex-on-audio3-audio2", "N60a-flex-time-on-baseline", "N60a (the exact base of N60/N60b) with Audio 3's Flex taken off and put back on by Studio's writer (its track block and the region's Flex container, start and end markers, written from the Flex-off state: should be Logic's N60a bytes), and Flex also switched on for Audio 2 (track block only, Automatic (Polyphonic); it has no region). Is Flex on for Audio 3 with its region there and playing as before; is Flex on for Audio 2 (header Flex button / mode pop-up); any alert?", Box::new(|p, d| {
            let s = p.flex.seq(d, 0x40000, 3).unwrap();
            s.turn_off();
            s.turn_on(1536004, PER_SAMPLE);
            let a2 = flexrec::envi_of(d, "Audio 2").expect("Audio 2");
            p.flex.track(d, a2).unwrap().block = flexrec::MODE_AUTO;
        })),
        ("W60-flex-marker-to-bar6-beat3", "N60a-flex-time-on-baseline", "N60a (Flex on, no edits) with Studio writing N60's Flex markers (Logic's transient markers, copied as N60 has them) but the dragged one (the transient at 9.59 s in the file) at tick 21120 = bar 6 beat 3 instead of N60's bar 7 (23040; unflexed it sits at 18412.8), mode Polyphonic as N60. Audio 3 in Flex view: where is that marker; is the audio before it stretched and after it compressed accordingly (compare the colouring with N60's); any alert?", Box::new(|p, d| {
            let n60 = std::fs::read(std::path::Path::new(&std::env::args().nth(1).unwrap()).join("N60-flex-time-marker-moved.logicx/Alternatives/000/ProjectData")).unwrap();
            let after = flexrec::Seq::read_at(&n60, 0x40000, 3).unwrap();
            let s = p.flex.seq(d, 0x40000, 3).unwrap();
            s.markers = after.markers.clone();
            assert_eq!(s.markers[1].src(), 460320);
            s.markers[1].set_pos((18412 << 16) | 0xcccc);
            s.move_marker(1, 21120 << 16);
            p.flex.track(d, 0x600000).unwrap().block = flexrec::MODE_POLY;
        })),
        ("W61-flex-pitch-note-plus1", "N61a-flex-pitch-mode-on", "N61a with the Flex Pitch record N61 changed (the note near bar 7, file sample 615782) given HALF of N61's change (N61: AE 47 37 -> CC CC 1F at bytes 10-12, 'about +2 semitones'; here -> 3D 8A 2B), and the region's pitch-edited byte as N61. Audio Track Editor, Flex Pitch: is that note +1 semitone from where it was (N61 +2), or did it move in TIME instead (the bytes read as its play position: 24631.28 -> 24619.54 ticks)?", Box::new(|p, d| {
            let s = p.flex.seq(d, 0x40000, 3).unwrap();
            let m = &mut s.markers[5];
            assert_eq!(m.src(), 615782);
            let (was, logic) = (m.pos(), (0x601fu64 << 16) | 0xcccc);
            m.set_pos(was - (was - logic) / 2);
            s.mark_pitch_edited();
        })),
        ("W61-v2-flex-pitch-record-as-N61", "N61a-flex-pitch-mode-on", "CONTROL for W61 (which showed no change): N61a with the one Flex record N61 changed set to N61's exact bytes (CC CC 1F at bytes 10-12 of the record for file sample 615782) and the pitch-edited byte as N61; every other chunk N61a's. The record decodes as that marker's play position (24631.28 -> 24607.80 ticks, a move 23.5 ticks earlier), not a pitch. Flex Pitch lane bars 6-7: does it now look like N61 (the small dot right of the last note gone) or still like N61a?", Box::new(|p, d| {
            let s = p.flex.seq(d, 0x40000, 3).unwrap();
            assert_eq!(s.markers[5].src(), 615782);
            s.markers[5].set_pos((0x601fu64 << 16) | 0xcccc);
            s.mark_pitch_edited();
        })),
        ("W61-v3-flex-record-moved-2x", "N61a-flex-pitch-mode-on", "As W61-v2 but that record moved twice as far as N61's (24631.28 -> 24584.32 ticks, 47 ticks earlier). Flex Pitch lane bars 6-7: compare with N61 / W61-v2: does the change grow (a time move), or does a note's pitch change?", Box::new(|p, d| {
            let s = p.flex.seq(d, 0x40000, 3).unwrap();
            let m = &mut s.markers[5];
            let (was, logic) = (m.pos(), (0x601fu64 << 16) | 0xcccc);
            m.set_pos(was - 2 * (was - logic));
            s.mark_pitch_edited();
        })),
        ("W61-v4-flex-pitch-note3-minus1.5", "N61c-base-flex-pitch-on-4-notes", "N61c-base (Flex Pitch on, tones C3 D3 E3 F3 on Audio 1) with note 3 (E3) given a Flex Pitch offset of -1.5 semitones by Studio (f32 @32 of its record = 00 00 C0 BF, edited bit as N61c/N61d). Audio Track Editor, Flex Pitch: does note 3 sit 1.5 semitones lower (between D#3 and D3), notes 1, 2, 4 unchanged; does it sound lower; any alert?", Box::new(|p, d| {
            let s = p.flex.seq(d, 0x40000, 2).unwrap();
            assert_eq!(s.markers[3].detected_pitch().round(), 52.0);
            s.markers[3].set_pitch_offset(-1.5);
        })),
    ];
    let mut md = String::new();
    let only: Vec<String> = a.collect();
    for (name, sample, what, f) in &list {
        if !only.is_empty() && !only.iter().any(|o| name.starts_with(o.as_str())) {
            continue;
        }
        let dest = out.join(format!("{name}.logicx"));
        copy_sample(&samples.join(format!("{sample}.logicx")), &dest);
        if name.starts_with("W58") {
            let media = dest.join("Media/Audio Files");
            std::fs::create_dir_all(&media).unwrap();
            for e in std::fs::read_dir(&n58).unwrap().flatten() {
                std::fs::copy(e.path(), media.join(e.file_name())).unwrap();
            }
        }
        let altp = dest.join("Alternatives/000");
        let data = std::fs::read(altp.join("ProjectData")).unwrap();
        let mut p = lg_core::project::read_project_data(&data).unwrap();
        f(&mut p, &data);
        let s = lg_core::save::save(&p, &data).unwrap();
        assert_ne!(s.data, data, "{name}: nothing written");
        std::fs::write(altp.join("ProjectData"), &s.data).unwrap();
        lg_core::save::update_metadata(&altp, &p);
        let back = lg_core::project::read_project_data(&s.data).unwrap();
        println!("{name}: {} bytes, flex seqs {}, left out {:?} {:?}", s.data.len(), back.flex.seqs.len(), s.left_out, s.unsaved);
        md.push_str(&format!("- {name}.logicx: {what}\n"));
    }
    std::fs::write(out.join("ECHOES-FLEX.md"), md).unwrap();
}
