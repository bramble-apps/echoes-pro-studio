//! Batch R8 test packages for the Mac: each a Logic-13 base from sample-files with one edit made
//! by Studio (the same edit as Logic's N-file, often with another value to prove the encoding).
//! `cargo run -p lg-core --example r8 -- <sample-files dir> <out dir>`; writes the packages and
//! ECHOES-R8.md (one line per package: what to check).

use lg_core::Project;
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

type Edit = Box<dyn Fn(&mut Project)>;

fn main() {
    let mut a = std::env::args().skip(1);
    let samples = std::path::PathBuf::from(a.next().expect("sample-files dir"));
    let out = std::path::PathBuf::from(a.next().unwrap_or_else(|| "r8".into()));
    std::fs::create_dir_all(&out).unwrap();
    let base = "N4x-baseline-E04-resaved";
    let list: Vec<(&str, &str, &str, &str, Edit)> = vec![
        ("W40-tempo-105", base, "000", "N4x with the project tempo 105 BPM (as N40: Song + tempo list). Does the LCD read 105; does the 4-note region play faster?", Box::new(|p| { p.tempo = 105.0; p.tempo_map = vec![(0, 105.0)] })),
        ("W53-track-renamed-Bass-Lead", base, "000", "N4x with track 1 renamed 'Bass Lead' (as N53). Does the track header and mixer read 'Bass Lead'; does it stay after changing the patch?", Box::new(|p| p.tracks[0].name = "Bass Lead".into())),
        ("W54-track-colour-index-3", base, "000", "N4x with track 1's colour set to palette index 3 (N54 used 0x4B). Which swatch (row, column) does Assign Track Color show selected; what colour are the header and region?", Box::new(|p| p.tracks[0].extra.color = Some(3))),
        ("W55-track-pan-plus-20", base, "000", "N4x with track 1's pan at +20 (N55 was -30). What does the pan knob read?", Box::new(|p| p.tracks[0].pan = 20.0 / 63.0)),
        ("W56-track-mute-on", base, "000", "N4x with track 1 muted (as N56). Is Mute lit in the header and the strip; is it silent?", Box::new(|p| p.tracks[0].mute = true)),
        ("W57-track-solo-on", base, "000", "N4x with track 1 soloed (as N57: the other strips muted by solo). Is Solo lit; does the transport's solo indicator show; is only track 1 heard; does un-soloing restore everything?", Box::new(|p| p.tracks[0].solo = true)),
        ("W45-new-empty-midi-region-bar9", base, "000", "N4x with a new empty MIDI region on track 1 from tick 23040 (bar 9 in 3/4), one bar long (N45 made one at bar 7). Is it there, one bar, empty, named like the track?", Box::new(|p| {
            let mut r = p.tracks[0].regions[0].clone();
            (r.source, r.origin, r.start, r.length) = (None, None, 23040, 2880);
            r.notes.clear();
            p.tracks[0].regions.push(r);
        })),
        ("W46-region-split-at-4800", base, "000", "N4x with the region split at tick 4800 (N46 split at 5760): two regions 3840-4800 and 4800-7680, notes before / after the cut. Are there two regions with the notes on the right sides; does playback sound as before?", Box::new(|p| split(p, 4800))),
        ("W47-region-moved-plus-2880", base, "000", "N4x with the region moved 2880 ticks (one 3/4 bar) later (N47 moved 1920). Where does it start (bar/beat); do its notes move with it?", Box::new(|p| {
            let r = &mut p.tracks[0].regions[0];
            r.start += 2880;
            for n in &mut r.notes {
                n.pos += 2880;
            }
        })),
        ("W48-region-length-2880", base, "000", "N4x with the region's length 2880 ticks (N48 shortened to 1920; it was 3840). Where does the region end; which notes still play?", Box::new(|p| p.tracks[0].regions[0].length = 2880)),
        ("W49-note-added-E3", base, "000", "N4x with a note E3 (pitch 64), velocity 90, at tick 5280, 480 long, added (N49 added one). Is it in the Piano Roll at the right place?", Box::new(|p| {
            let r = &mut p.tracks[0].regions[0];
            let mut n = r.notes[0];
            (n.pitch, n.velocity, n.pos, n.len) = (64, 90, 5280, 480);
            r.notes.push(n);
            r.notes.sort_by_key(|n| n.pos);
        })),
        ("W50-note-minus-2-semitones", base, "000", "N4x with the first note 2 semitones lower (N50 raised one by 1). What pitch is the first note?", Box::new(|p| p.tracks[0].regions[0].notes[0].pitch -= 2)),
        ("W51-note-velocity-100", base, "000", "N4x with the first note's velocity 100 (N51 set 64). What velocity does the event list show?", Box::new(|p| p.tracks[0].regions[0].notes[0].velocity = 100)),
        ("W52-note-length-tripled", base, "000", "N4x with the first note 3x as long (N52 doubled one). What length does the event list show?", Box::new(|p| p.tracks[0].regions[0].notes[0].len *= 3)),
        ("W41-tempo-change-bar5-100", base, "000", "N4x with a tempo change at bar 5 to 100 BPM (120 before; N41 used 110). Does the Tempo track show 120 then 100 from bar 5?", Box::new(|p| p.tempo_map = vec![(0, 120.0), (4 * 2880, 100.0)])),
        ("W42-signature-6-8-at-bar4", base, "000", "N4x with a time signature change to 6/8 at bar 4 (3/4 before; N42 put 4/4 at bar 3). Does the Signature track show 6/8 at bar 4 and the ruler follow?", Box::new(|p| p.global.signatures = vec![(3, 6, 8)])),
        ("W43-marker-added-bar6", base, "000", "N4x with a marker at bar 6 under Logic's default name (as N43 at bar 4). Is 'Marker 1' at bar 6 in the Marker track and list?", Box::new(|p| p.markers = vec![lg_core::markers::Marker::new(5 * 2880, "Marker 1")])),
        ("W44-marker-renamed-Bridge", "N43-marker-added-bar4", "000", "N43 (marker at bar 4) with the marker renamed 'Bridge' (N44 used Chorus). Does it read Bridge in the Marker track and list?", Box::new(|p| p.markers[0].1 = "Bridge".into())),
        ("W73-eq-band1-gain-plus3.5", base, "000", "N4x with Channel EQ band 1 (the 100 Hz band N73 nudged) gain +3.5 dB (N73 +0.1). What does the band's gain read in the EQ window; is the curve raised there?", plug(&samples, base, "N73-eq-band1-gain-plus6", "Channel EQ", 3.5)),
        ("W73b-eq-band1-gain-minus9", base, "000", "N4x with Channel EQ band 1 gain -9 dB (N73b -0.1). What does the gain read?", plug(&samples, base, "N73b-eq-band1-gain-minus6", "Channel EQ", -9.0)),
        ("W74-compressor-threshold-minus18", "N7x-baseline-E13-resaved", "000", "N7x with the Deluxe Classic track's Compressor threshold at -18 dB (N74 -30). What does Threshold read?", plug(&samples, "N7x-baseline-E13-resaved", "N74-compressor-threshold-minus30", "Compressor", -18.0)),
        ("W75-chromaverb-wet-70", "N7x-baseline-E13-resaved", "000", "N7x with ChromaVerb Wet at 70 % (N75 30). What does Wet read?", plug(&samples, "N7x-baseline-E13-resaved", "N75-chromaverb-wet-30", "ChromaVerb", 70.0)),
        ("W71-audio-input-3", "N02-new-audio-track", "000", "N02 with the Audio 1 strip's input set to Input 3 (hardware input, number 2; N71 was Input 2): AuCO @0xE6/@0xE8 with @0x82 as Logic writes it. What does the strip's input slot read?", Box::new(|p| p.tracks[1].extra.input = Some((1, 2)))),
        ("W63-session-player-style-funk-rock", "N6x-baseline-E09-resaved", "000", "N6x with the Drummer's style Pop Rock -> Funk Rock, Change Patch off, the region renamed 'Drummer - Funk Rock' (as N63, which went to Retro Rock). Studio writes the style (GenM) and the name, NOT new notes: does the Session Player editor show Funk Rock; does Logic regenerate the region on open or keep the old pattern; any alert?", Box::new(|p| {
            let t = p.tracks.iter_mut().find(|t| t.kind == lg_core::TrackKind::Drummer).unwrap();
            t.extra.drummer_style = Some("Acoustic Drummer - Funk Rock".into());
            t.regions[0].name = "Drummer - Funk Rock".into();
        })),
        ("W65-score-staff-style-piano", base, "000", "N4x with the region's staff style set to Piano (Styl 0x04; N65 chose Bass). Score: what does the region's Style pop-up read; is it a grand staff?", Box::new(|p| p.tracks[0].regions[0].ext.staff_style = Some(0x04))),
        ("W66-score-text-Hi-Mac", base, "000", "N4x with a Score text 'Hi Mac' at tick 4800 (N66 put 'Hello' on the third note). Score: is 'Hi Mac' above the staff there; does the Event List show it?", Box::new(|p| p.tracks[0].regions[0].ext.score_texts = vec![(4800, "Hi Mac".into())])),
        ("W71-v2-audio-input-2", "N02-new-audio-track", "000", "N02 with the Audio 1 strip's input set to Input 2 (hardware input, number 1), written exactly as Logic's N71 (W71's Input 3 was dimmed on the Mac's 1-channel interface). What does the strip's input slot read; does it survive a re-save?", Box::new(|p| p.tracks[1].extra.input = Some((1, 1)))),
        ("W72-delete-middle-of-three-tracks", "N01b-third-instrument-track", "000", "N01b (three instrument tracks) with the middle track (track 2) deleted (N72 deleted the last of two): its strip emptied, units, mixer object, track record and patch GenM removed, the channel list and automation rows renumbered. Are two tracks left (1 and the old 3), the mixer without Inst 2's patch, the third track's strip and patch intact; any alert?", Box::new(|p| { p.tracks.remove(1); })),
        ("W63-v2-session-player-style-retro-rock", "N6x-baseline-E09-resaved", "000", "N6x with the Drummer's style Pop Rock -> Retro Rock as Logic's N63: GenM id 0 AND now the region's own generator memento (character, preset AM Gold names) rewritten, the region renamed 'Drummer - Retro Rock' with the MSeq fields after the name in place (W63 lost them: the region shrank to a sliver). The notes and the preset's slider values stay Pop Rock's. Does the Session Player editor show Retro Rock / AM Gold; is the region its full length; does Logic regenerate it?", Box::new(|p| {
            let t = p.tracks.iter_mut().find(|t| t.kind == lg_core::TrackKind::Drummer).unwrap();
            t.extra.drummer_style = Some("Acoustic Drummer - Retro Rock".into());
            t.regions[0].name = "Drummer - Retro Rock".into();
        })),
        ("W09-v2-delete-drummer-track", "N6x-baseline-E09-resaved", "000", "N6x (E09 saved by Logic 13) with the Drummer track SoCal deleted with its region, as Logic's N03: strip emptied, units, mixer object, track record, region sequence + generator memento, patch GenM and its Drummer state removed, rows renumbered, Deluxe Classic selected. Is only Deluxe Classic left, with its region and automation; the mixer without SoCal; any alert?", Box::new(|p| { let d = p.tracks.iter().position(|t| t.kind == lg_core::TrackKind::Drummer).unwrap(); p.tracks.remove(d); })),
        ("W68-arrangement-Verse-4-bars", base, "000", "N4x with its first arrangement marker 'Verse' from bar 1, 4 bars (11520 ticks) long (N68 made Logic's default 'Intro', 8 bars): new global list, title list GenM + SngO, Song records. Global tracks: is 'Verse' on the Arrangement track, 4 bars; any alert?", Box::new(|p| p.arrangement = vec![(0, 11520, "Verse".into())])),
        ("W62-drummer-preset-echo-park", "N6x-baseline-E09-resaved", "000", "N6x with the Drummer's Session Player preset Half-pipe -> Echo Park as Logic's N62: the region's generator memento (preset names, every parameter value, the editor values) and GenM 0's parametersWhereChangedAfterCharacterRecall written; the region's NOTES are kept (Half-pipe's pattern: Studio can't regenerate Logic's). Session Player editor: does the preset pop-up read Echo Park; do Complexity / Intensity and the other settings show Echo Park's; does Logic regenerate the region on open or keep the old pattern; any alert?", Box::new(|p| {
            let t = p.tracks.iter_mut().find(|t| t.kind == lg_core::TrackKind::Drummer).unwrap();
            t.extra.drummer_preset = Some("Echo Park".into());
        })),
        ("W69-chords-Bbmaj7-over-D-bar2-Em-bar5", base, "000", "N4x with a first Chord track written by Studio as Logic's N69 / N69b: Bbmaj7/D at bar 2 for 2 bars, Em at bar 5 for 1 bar (3/4), one region per chord. Not seen in a Logic file: maj7 and minor triads' second-unit byte 2 (07 without a bass, 02 with one: guessed from N69b's F#m7/A) and no chord scale (00 7F 00 00, as the E-files' Session Player chords). Global tracks: does the Chord track read Bbmaj7/D (bars 2-3) and Em (bar 5); does the chord editor show bass D and the right notes; which Scale does it show; any alert?", Box::new(|p| p.global.chords = vec![(2880, 5760, "Bbmaj7/D".into()), (11520, 2880, "Em".into())])),
        ("W69-v2-chords-Bbmaj7-over-D-bar2-Em-bar5", base, "000", "W69 again (Bbmaj7/D bars 2-3, Em bar 5) with the chord's spelling and scale now written as N69 / N69b store them (W69 left them out, so Logic spelled A#maj7/Cx): second unit @12 0x80, @13 = accidental << 4 | root (natural 2, sharp 3 from C / G / F#; FLAT = 1 is a guess: no flat sample), @14 the scale (nearest major key holding the chord: Bb Lydian, E Phrygian; reproduces N69's C Ionian, G Mixolydian and N69b's F# Phrygian). Chord track: does it read Bbmaj7/D and Em; which Scale does the chord editor show for each; any alert?", Box::new(|p| p.global.chords = vec![(2880, 5760, "Bbmaj7/D".into()), (11520, 2880, "Em".into())])),
        ("W67-smart-knob1-to-volume", base, "000", "N4x with Smart Knob 1 (N67 re-mapped Knob 7 'Stereo') re-mapped from its Vintage Electric Piano parameter to Automation > Volume, as Logic's N67 writes it: the mapping archive's MABaseplateParameterMapping (parameter index 7, saved value 90/127), the label archive's empty label for 'Smart Knob 1', the strip's AuCO @0x74 bit 4. Smart Controls: does Knob 1 read Volume and move the channel fader (range -inf..+6 dB); Knob 7 still Stereo; any alert?", Box::new(|p| {
            let k = p.tracks[0].extra.smart_controls.iter_mut().find(|x| x.0 == 0).unwrap();
            k.1 = lg_core::smartmap::SmartTarget::Volume;
        })),
        ("W69-v3-chords-Bbmaj7-over-D-bar2-Em-bar5", base, "000", "W69-v2 again (Bbmaj7/D bars 2-3, Em bar 5) with the root's accidental also in chord byte 4 as N69c stores it (1 flat, 2 natural, 3 sharp; W69-v2 wrote 3 there, the note count, so Logic spelled sharps). Now byte for byte as N69c's Bbmaj7/D (scale Bb Lydian). Chord track: does it read B\u{266d}maj7/D and Em; any alert?", Box::new(|p| p.global.chords = vec![(2880, 5760, "Bbmaj7/D".into()), (11520, 2880, "Em".into())])),
        ("W70-send-to-bus3-new-aux", base, "000", "N4x with Inst 1's first send to Bus 3 (N70 sent to Bus 2): the send unit, Bus 3's new UUID and Logic's new aux (Aux 1, input Bus 3: strip in use, mixer object, channel list row, automation sequence, Song records) as N70 writes them. Mixer: does Inst 1's Sends slot read Bus 3 at 0 dB; is there an Aux 1 strip with input Bus 3 between Click and Stereo Out; does the send reach the aux; any alert?", Box::new(|p| {
            let from = p.mixer.strips.iter().position(|s| s.kind == lg_core::mixer::StripKind::Instrument && s.number == 0).unwrap();
            p.mixer.sends.push(lg_core::mixer::Send { from, bus: 2, level_db: 0.0, pre: false });
        })),
    ];
    let mut md = String::from("Batch R8 (studio-fin-a). Report each as one line in roundtrip/reports/RESULTS-R8.tsv (package, opens y/n + any alert, what you saw):\n");
    let only: Vec<String> = a.collect();
    for (name, sample, alt, what, f) in &list {
        if !only.is_empty() && !only.iter().any(|o| name.starts_with(o.as_str())) {
            continue;
        }
        let dest = out.join(format!("{name}.logicx"));
        copy_sample(&samples.join(format!("{sample}.logicx")), &dest);
        let altp = dest.join(format!("Alternatives/{alt}"));
        let data = std::fs::read(altp.join("ProjectData")).unwrap();
        let mut p = lg_core::project::read_project_data(&data).unwrap();
        f(&mut p);
        let s = lg_core::save::save(&p, &data).unwrap();
        std::fs::write(altp.join("ProjectData"), &s.data).unwrap();
        lg_core::save::update_metadata(&altp, &p);
        let back = lg_core::project::read_project_data(&s.data).unwrap();
        println!("{name}: {} bytes, tracks {:?}, left out {:?} {:?}", s.data.len(), back.tracks.iter().map(|t| t.name.as_str()).collect::<Vec<_>>(), s.left_out, s.unsaved);
        md.push_str(&format!("- {name}.logicx: {what}\n"));
    }
    // (Live Loops: the grid writer on the active alternative, 001)
    if only.is_empty() || only.iter().any(|o| "W64".starts_with(o.as_str()) || o.starts_with("W64")) {
        let name = "W64-live-loops-midi-cell-row1-scene5";
        let dest = out.join(format!("{name}.logicx"));
        copy_sample(&samples.join("N64a-baseline-E23-resaved.logicx"), &dest);
        let altp = dest.join("Alternatives/001");
        let data = std::fs::read(altp.join("ProjectData")).unwrap();
        let o = lg_core::liveloops::write(&data, &[lg_core::liveloops::Edit::NewMidi { row: 0, scene: 4 }]).expect("the new cell");
        std::fs::write(altp.join("ProjectData"), &o).unwrap();
        println!("{name}: {} bytes", o.len());
        md.push_str(&format!("- {name}.logicx: N64a (alternative 001 active) with a new empty MIDI cell made by Studio as Logic's N64 (Clip, its track-type sequence named after the row's channel 'Inst 1', the slot, the Song's reserved records), in row 1 (Inst 1), scene 5 (N64 used scene 3). Live Loops grid: is there an empty MIDI cell 'Inst 1' in row 1 column 5 (the old cell in column 2 kept); can you record or draw into it; any alert?\n"));
    }
    std::fs::write(out.join("ECHOES-R8.md"), md).unwrap();
}

fn split(p: &mut Project, at: u32) {
    let r = &mut p.tracks[0].regions[0];
    let mut right = r.clone();
    (right.origin, right.source) = (r.source, None);
    right.length = r.start + r.length - at;
    right.start = at;
    right.notes.retain(|n| n.pos >= at);
    r.notes.retain(|n| n.pos < at);
    r.length = at - r.start;
    p.tracks[0].regions.push(right);
}

/// The edit Logic made in `after` to `plugin` (the one parameter that differs from `base`), with
/// `value` instead.
fn plug(samples: &Path, base: &str, after: &str, plugin: &'static str, value: f32) -> Edit {
    let read = |n: &str| lg_core::project::read_project_data(&std::fs::read(samples.join(format!("{n}.logicx/Alternatives/000/ProjectData"))).unwrap()).unwrap();
    let (b, a) = (read(base), read(after));
    let mut at = None;
    for (t, (bt, at_)) in b.tracks.iter().zip(&a.tracks).enumerate() {
        for (u, (bu, au)) in bt.plugins.iter().zip(&at_.plugins).enumerate() {
            if bu.name == plugin {
                if let Some(k) = bu.params.iter().zip(&au.params).position(|(x, y)| x.to_bits() != y.to_bits()) {
                    at = Some((t, u, k));
                }
            }
        }
    }
    let (t, u, k) = at.expect("the changed parameter");
    println!("{after}: {plugin} parameter {k} on track {t}");
    Box::new(move |p: &mut Project| p.tracks[t].plugins[u].params[k] = value)
}
