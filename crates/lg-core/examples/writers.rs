//! Test packages for the Mac from the track writers (newtrack.rs) and the fader fix.
//! `cargo run -p lg-core --example writers -- <sample-files dir> <out dir>`
//!
//! W01-v2 / W02-v2: new projects with two tracks (Keys + Pad; Keys + Vocal), E00 + add_track.
//! W01-bisect-usel: Logic's own N01 with only its undo chunk (USEl) cut out (what the old W01
//! template did), to tell whether that is what Logic calls corrupted.
//! W04 / W05: E02 + a new instrument track "Keys 2" / a new audio track "Vocal".
//! W07: E09 with its two tracks swapped (as N04). Q03-v2: E09 track 1 at -4.4 dB.

use lg_core::{Project, Track, TrackKind};
use std::path::Path;

fn track(name: &str, kind: TrackKind) -> Track {
    Track { name: name.into(), kind, channel: 0, row: 0, regions: Vec::new(), volume_db: 0.0, pan: 0.0, mute: false, solo: false, plugins: Vec::new(), automation: Vec::new(), extra: Default::default() }
}

fn copy_sample(src: &Path, dest: &Path) {
    let _ = std::fs::remove_dir_all(dest);
    lg_core::package::copy_dir(src, dest).unwrap();
    let _ = std::fs::remove_dir_all(dest.join("Alternatives/000/Project File Backups"));
    let _ = std::fs::remove_file(dest.join("Alternatives/000/WindowImage.jpg"));
    let stem = dest.file_stem().unwrap().to_string_lossy().into_owned();
    lg_core::package::rename(dest, 0, &stem).unwrap();
}

fn edit(samples: &Path, out: &Path, sample: &str, name: &str, f: impl FnOnce(&mut Project)) {
    let dest = out.join(format!("{name}.logicx"));
    copy_sample(&samples.join(format!("{sample}.logicx")), &dest);
    let alt = dest.join("Alternatives/000");
    let data = std::fs::read(alt.join("ProjectData")).unwrap();
    let mut p = lg_core::project::read_project_data(&data).unwrap();
    f(&mut p);
    let s = lg_core::save::save(&p, &data).unwrap();
    std::fs::write(alt.join("ProjectData"), &s.data).unwrap();
    lg_core::save::update_metadata(&alt, &p);
    report(name, &dest, &s.left_out);
}

fn report(name: &str, dest: &Path, left: &[String]) {
    let back = lg_core::open(dest).unwrap();
    let data = std::fs::read(dest.join("Alternatives/000/ProjectData")).unwrap();
    let n = lg_core::chunks::walk(&data).map(|c| c.len()).unwrap_or(0);
    println!("{name}: {n} chunks to EOF; tracks {:?}; left out {left:?}", back.tracks.iter().map(|t| (t.name.as_str(), t.kind, (t.volume_db * 10.0).round() / 10.0)).collect::<Vec<_>>());
}

fn main() {
    let mut a = std::env::args().skip(1);
    let samples = std::path::PathBuf::from(a.next().expect("sample-files dir"));
    let out = std::path::PathBuf::from(a.next().unwrap_or_else(|| "writers".into()));
    std::fs::create_dir_all(&out).unwrap();
    let new = |tracks: Vec<Track>| Project { name: "Untitled".into(), tempo: 120.0, tempo_map: vec![(0, 120.0)], signature: (4, 4), key: "C major".into(), sample_rate: 48000, tracks, ..Default::default() };
    for (name, p) in [("W01-v2-new-two-instrument-tracks", new(vec![track("Keys", TrackKind::Instrument), track("Pad", TrackKind::Instrument)])), ("W02-v2-new-instrument-and-audio-track", new(vec![track("Keys", TrackKind::Instrument), track("Vocal", TrackKind::Audio)]))] {
        let dest = out.join(format!("{name}.logicx"));
        let _ = std::fs::remove_dir_all(&dest);
        let (s, _) = lg_core::newproj::save_new(&p, &dest, false).unwrap();
        report(name, &dest, &s.left_out);
    }
    // the bisect: N01 as Logic wrote it, minus USEl
    let dest = out.join("W01-bisect-usel-N01-without-undo.logicx");
    copy_sample(&samples.join("N01-new-instrument-track.logicx"), &dest);
    let pd = dest.join("Alternatives/000/ProjectData");
    let data = std::fs::read(&pd).unwrap();
    let body: Vec<u8> = lg_core::chunks::walk(&data).unwrap().iter().filter(|c| !c.is("USEl")).flat_map(|c| c.raw.to_vec()).collect();
    let mut cut = data[..24].to_vec();
    cut[0x10..0x14].copy_from_slice(&(body.len() as u32).to_le_bytes());
    cut.extend(body);
    std::fs::write(&pd, cut).unwrap();
    report("W01-bisect-usel-N01-without-undo", &dest, &[]);
    edit(&samples, &out, "E02-4-notes", "W04-E02-new-instrument-track-Keys-2", |p| p.tracks.push(track("Keys 2", TrackKind::Instrument)));
    edit(&samples, &out, "E02-4-notes", "W05-E02-new-audio-track-Vocal", |p| p.tracks.push(track("Vocal", TrackKind::Audio)));
    edit(&samples, &out, "E09-drummer-region", "W07-E09-track-order-swapped", |p| p.tracks.reverse());
    edit(&samples, &out, "E09-drummer-region", "Q03-v2-E09-fader-minus-4.4dB", |p| p.tracks[0].volume_db = -4.4);
    edit(&samples, &out, "R01-render-Compressor-Opto", "W08-R01-audio-region-repeated-once", |p| {
        let t = p.tracks.iter_mut().find(|t| t.regions.iter().any(|r| r.audio.is_some())).unwrap();
        let mut c = t.regions.iter().find(|r| r.audio.is_some()).unwrap().clone();
        c.origin = c.source.take();
        c.start += c.length;
        c.name = format!("{}.1", c.name);
        t.regions.push(c);
    });
    edit(&samples, &out, "E08-volume-automation", "W10-E08-plugin-automation-slot2-param22", |p| {
        let t = p.tracks.iter_mut().find(|t| !t.automation.is_empty()).unwrap();
        t.automation.push(lg_core::project::AutoLane { plugin: Some((2, 0x16)), points: vec![(3840, 127), (24640, 32)], ..Default::default() });
    });
    edit(&samples, &out, "R01-render-Compressor-Opto", "W11-R01-audio-region-gain-minus2", |p| {
        p.tracks.iter_mut().flat_map(|t| t.regions.iter_mut()).find(|r| r.audio.is_some()).unwrap().props.gain = -2;
    });
    let eq = |p: &mut Project| -> usize { p.tracks.iter().position(|t| t.plugins.iter().any(|u| u.name == "Channel EQ")).unwrap() };
    edit(&samples, &out, "E04-channel-eq-default", "W13-E04-channel-eq-removed", |p| {
        let t = eq(p);
        p.tracks[t].plugins.retain(|u| u.name != "Channel EQ");
    });
    edit(&samples, &out, "E04-channel-eq-default", "W14-E04-eq-replaced-by-compressor", |p| {
        let t = eq(p);
        p.tracks[t].plugins.iter_mut().find(|u| u.name == "Channel EQ").unwrap().name = "Compressor".into();
    });
    edit(&samples, &out, "E04-channel-eq-default", "W15-E04-channel-eq-bypassed", |p| {
        let t = eq(p);
        p.tracks[t].plugins.iter_mut().find(|u| u.name == "Channel EQ").unwrap().bypass = true;
    });
    edit(&samples, &out, "E07-send-bus1", "W16-v2-E07-send-minus12dB", |p| p.mixer.sends[0].level_db = -12.0);
    edit(&samples, &out, "E07-send-bus1", "W23-E07-send-minus35dB", |p| p.mixer.sends[0].level_db = -35.0);
    edit(&samples, &out, "E07-send-bus1", "W17-E07-send-pre-fader", |p| p.mixer.sends[0].pre = true);
    for (name, curve) in [("W21a-E08-volume-point-lowered-to-51", 0i8), ("W21b-E08-volume-segment-curved", 87)] {
        edit(&samples, &out, "E08-volume-automation", name, |p| {
            let t = p.tracks.iter().position(|t| !t.automation.is_empty()).unwrap();
            let l = p.tracks[t].automation.iter_mut().find(|l| l.param == 7 && l.plugin.is_none()).unwrap();
            l.points[1].1 = 51;
            if curve != 0 {
                l.curves = vec![(l.points[0].0, curve)];
            }
        });
    }
    // W10-v2: E08's Channel EQ Peak 4 Gain (slot 2, id 0x16; ±24 dB, linear) at bar 3 = +6 dB and
    // bar 5 = -6 dB (E08 is 3/4: bar 1 = tick 3840, 2880 a bar), 8.24 values as N26b
    edit(&samples, &out, "E08-volume-automation", "W10-v2-E08-peak4-gain-bar3-plus6-bar5-minus6", |p| {
        let t = p.tracks.iter_mut().find(|t| !t.automation.is_empty()).unwrap();
        let raw = |db: f64| lg_core::events::plugin_value_raw((db + 24.0) / 48.0);
        let pts = [(3840 + 2 * 2880, 6.0), (3840 + 4 * 2880, -6.0)];
        t.automation.push(lg_core::project::AutoLane { plugin: Some((2, 0x16)), points: pts.iter().map(|&(k, d)| (k, ((raw(d) as f64) / 16_777_216.0).round() as u8)).collect(), fine: pts.iter().map(|&(k, d)| (k, raw(d))).collect(), ..Default::default() });
    });
    // W12-v2: a default Compressor in E04's Audio FX slot 2 (unit 4), as N07b
    edit(&samples, &out, "E04-channel-eq-default", "W12-v2-E04-compressor-added-slot2", |p| {
        let t = p.tracks.iter_mut().find(|t| t.plugins.iter().any(|u| u.name == "Channel EQ")).unwrap();
        let mut c = lg_core::plugin::read_unit(lg_core::plugin::default_unit("Compressor").unwrap()).unwrap();
        c.slot = 4;
        t.plugins.push(c);
    });
    edit(&samples, &out, "N32-audio-region-repeated-once", "W22-v2-N32-crossfade-between-regions", |p| {
        let mut rs: Vec<&mut lg_core::project::Region> = p.tracks.iter_mut().flat_map(|t| t.regions.iter_mut()).filter(|r| r.audio.is_some()).collect();
        rs.sort_by_key(|r| r.start);
        rs[0].props.fade_types.1 = 5;
        rs[1].props.fade_types.0 = 0x80;
        rs[1].props.fade_in = (0, 0);
    });
    edit(&samples, &out, "E02-4-notes", "Q03-v3-E02-fader-minus-4.4dB", |p| p.tracks[0].volume_db = -4.4);
}
