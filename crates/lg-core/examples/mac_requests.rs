//! Throwaway: makes the Studio-saved packages for MAC-QUESTIONS.md 1-15 (request round R2).
//! `mac_requests <samples dir> <out dir>`
use lg_core::{markers::Marker, package, project, project::Project, save};
use std::path::{Path, PathBuf};

const BAR: u32 = 3840;

fn wav(path: &Path, secs: f64) {
    let n = (48000.0 * secs) as u32;
    let mut w = b"RIFF".to_vec();
    w.extend((36 + n * 2).to_le_bytes());
    w.extend(b"WAVEfmt ");
    w.extend(16u32.to_le_bytes());
    w.extend([1, 0, 1, 0]);
    w.extend(48000u32.to_le_bytes());
    w.extend(96000u32.to_le_bytes());
    w.extend([2, 0, 16, 0]);
    w.extend(b"data");
    w.extend((n * 2).to_le_bytes());
    for i in 0..n {
        let s = ((i as f64 * 440.0 * std::f64::consts::TAU / 48000.0).sin() * 8000.0) as i16;
        w.extend(s.to_le_bytes());
    }
    std::fs::write(path, w).unwrap();
}

/// Copies `src` to `out/name`, opens it as Studio does, applies `edit`, saves it as Studio does
/// (backup only when asked), returns the package.
fn make(samples: &Path, out: &Path, src: &str, name: &str, edit: impl FnOnce(&mut Project, &Path)) -> PathBuf {
    let dst = out.join(name);
    let _ = std::fs::remove_dir_all(&dst);
    package::copy_dir(&samples.join(src), &dst).unwrap();
    // (E23 was left open on its second alternative "AltTwo": the questions are about 000)
    if package::active(&dst).is_some_and(|a| a.key != 0) {
        package::set_active(&dst, 0).unwrap();
        println!("{name}: switched to alternative 000");
    }
    save_once(&dst, None, edit);
    dst
}

fn save_once(pkg: &Path, backup: Option<usize>, edit: impl FnOnce(&mut Project, &Path)) {
    let alt = package::active(pkg).unwrap().dir;
    let orig = std::fs::read(alt.join("ProjectData")).unwrap();
    let p = project::open(pkg).unwrap();
    let mut e = p.clone();
    edit(&mut e, pkg);
    let s = save::save(&e, &orig).unwrap();
    assert!(s.data != orig, "{}: nothing changed", pkg.display());
    if let Some(k) = backup {
        package::make_backup(&alt, k).unwrap();
    }
    std::fs::write(alt.join("ProjectData"), &s.data).unwrap();
    save::update_metadata(&alt, &e);
    println!("{}: unsaved {:?} automation {:?} left_out {:?}", pkg.file_name().unwrap().to_string_lossy(), s.unsaved, s.unsaved_automation, s.left_out);
}

fn track(p: &Project, name: &str) -> usize {
    p.tracks.iter().position(|t| t.name == name).unwrap_or_else(|| panic!("track {name}: {:?}", p.tracks.iter().map(|t| &t.name).collect::<Vec<_>>()))
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let (sm, out) = (PathBuf::from(&a[1]), PathBuf::from(&a[2]));
    std::fs::create_dir_all(&out).unwrap();
    let (e00, e02, e04, e07, e23, e24, r01) = ("E00-empty-1-SI-track.logicx", "E02-4-notes.logicx", "E04-channel-eq-default.logicx", "E07-send-bus1.logicx", "E23-live-loops-base.logicx", "E24-groups.logicx", "R01-render-Compressor-Opto.logicx");
    let open = |p: &Path| project::open(p).unwrap();

    // Q1 track name
    let q = make(&sm, &out, e23, "Q01-E23-track-renamed.logicx", |p, _| {
        let t = track(p, "Deluxe Classic");
        p.tracks[t].name = "Keys Renamed".into();
    });
    assert!(open(&q).tracks.iter().any(|t| t.name == "Keys Renamed"));

    // Q2 region name + inspector
    let q = make(&sm, &out, e23, "Q02-E23-region-renamed-inspector.logicx", |p, _| {
        let t = track(p, "Deluxe Classic");
        let r = p.tracks[t].regions.iter_mut().find(|r| r.name == "RenamedRegionXY").expect("region");
        r.name = "Chorus Keys".into();
        r.props.looped = false;
        r.props.velocity = -5;
        r.props.transpose = -12;
    });
    let b = open(&q);
    let r = b.tracks.iter().flat_map(|t| &t.regions).find(|r| r.name == "Chorus Keys").expect("Q2 back");
    assert_eq!((r.props.looped, r.props.velocity, r.props.transpose), (false, -5, -12));

    // Q3 fader / pan / mute / solo
    let mut q3 = String::new();
    let _ = std::fs::remove_dir_all(out.join("Q03-E23-fader-pan-mute-solo.logicx"));
    // (the first sample with two or more tracks whose strip Studio matches: E24's audio tracks
    // and E23's keyboard track aren't matched to a strip by the reader yet)
    let pick = |p: &Project| (0..p.tracks.len()).find(|&i| p.mixer.track_strip[i].is_some() && !p.tracks[i].name.starts_with('@'));
    let src3 = [e24, "E09-drummer-region.logicx", e07, e02].into_iter().find(|s| pick(&project::open(&sm.join(s)).unwrap()).is_some()).unwrap();
    let name3 = format!("Q03-{}-fader-pan-mute-solo.logicx", &src3[..3]);
    println!("Q3 source {src3}");
    let q = make(&sm, &out, src3, &name3, |p, _| {
        let has = |i: usize| p.mixer.track_strip[i].is_some();
        let m = (0..p.tracks.len()).find(|&i| has(i) && p.tracks[i].name == "Deluxe Classic").or_else(|| (0..p.tracks.len()).find(|&i| has(i) && !p.tracks[i].name.starts_with('@'))).unwrap();
        q3 = p.tracks[m].name.clone();
        let t = &mut p.tracks[m];
        t.volume_db = lg_core::mixer::fader_to_db(70.0);
        t.pan = 16.0 / 63.0;
        t.mute = !t.mute;
        t.solo = true;
        println!("Q3 track '{}' mute now {} fader70 = {:.2} dB", t.name, t.mute, t.volume_db);
    });
    let b = open(&q);
    let t = &b.tracks[track(&b, &q3)];
    assert_eq!((lg_core::mixer::db_to_fader(t.volume_db).round(), (t.pan * 63.0).round(), t.solo), (70.0, 16.0, true));

    // Q4 aux fader / mute
    let q = make(&sm, &out, e07, "Q04-E07-aux1-minus10dB-muted.logicx", |p, _| {
        let x = p.mixer.auxes()[0];
        let s = &mut p.mixer.strips[x];
        println!("Q4 aux '{}' was {:.2} dB mute {}", s.name, s.volume_db, s.mute);
        s.volume_db = -10.0;
        s.mute = true;
    });
    let b = open(&q);
    let s = &b.mixer.strips[b.mixer.auxes()[0]];
    println!("Q4 back {:.2} dB mute {}", s.volume_db, s.mute);
    assert!((s.volume_db + 10.0).abs() < 0.25 && s.mute, "{} {}", s.volume_db, s.mute);

    // Q5 groups
    let q = make(&sm, &out, e24, "Q05-E24-group-membership-settings.logicx", |p, _| {
        let (a, b) = (p.mixer.track_group.iter().position(|g| *g == 1).unwrap(), p.mixer.track_group.iter().position(|g| *g == 2).unwrap());
        let (ca, cb) = (p.tracks[a].channel, p.tracks[b].channel);
        println!("Q5 '{}' -> Group 2, '{}' -> no group", p.tracks[a].name, p.tracks[b].name);
        for i in 0..p.tracks.len() {
            if p.tracks[i].channel == ca {
                p.mixer.track_group[i] = 2;
            } else if p.tracks[i].channel == cb {
                p.mixer.track_group[i] = 0;
            }
        }
        p.mixer.groups[0].mask = [0x07, 0x01, 0x40, 0x81];
    });
    let b = open(&q);
    assert_eq!(b.mixer.groups[0].mask, [0x07, 0x01, 0x40, 0x81]);
    println!("Q5 back groups {:?}", b.mixer.track_group);

    // Q6 Channel EQ band 4 (Peak 2, 250 Hz) gain +6 dB
    let mut gi = 0;
    let q = make(&sm, &out, e04, "Q06-E04-channel-eq-band4-plus6dB.logicx", |p, _| {
        let u = p.tracks.iter_mut().flat_map(|t| t.plugins.iter_mut()).find(|u| u.name == "Channel EQ").expect("Channel EQ on a track");
        let f = u.params.iter().position(|v| *v == 250.0).expect("250 Hz band");
        gi = f + 1;
        println!("Q6 params[{}..{}] = {:?}", f - 1, f + 3, &u.params[f - 1..f + 3]);
        u.params[gi] = 6.0;
    });
    let b = open(&q);
    assert_eq!(b.tracks.iter().flat_map(|t| &t.plugins).find(|u| u.name == "Channel EQ").unwrap().params[gi], 6.0);

    // Q7 signature + key
    let q = make(&sm, &out, e02, "Q07-E02-signature-3-4-key-F-minor.logicx", |p, _| {
        p.signature = (3, 4);
        p.key = "F minor".into();
    });
    let b = open(&q);
    assert_eq!((b.signature, b.key.as_str()), ((3, 4), "F minor"));

    // Q8 third tempo
    let q = make(&sm, &out, e23, "Q08-E23-tempo-90.5-at-bar-13.logicx", |p, _| {
        println!("Q8 tempo map was {:?}", p.tempo_map);
        p.tempo_map.push((12 * BAR, 90.5));
    });
    assert_eq!(open(&q).tempo_map.last(), Some(&(12 * BAR, 90.5)));

    // Q9 markers
    let q = make(&sm, &out, e00, "Q09a-E00-markers-Top-Bridge.logicx", |p, _| {
        p.markers = vec![Marker::new(0, "Top"), Marker::new(2 * BAR, "Bridge")];
    });
    assert_eq!(open(&q).markers.iter().map(|m| m.1.as_str()).collect::<Vec<_>>(), ["Top", "Bridge"]);
    let q = make(&sm, &out, e23, "Q09b-E23-arrangement-Verse1-Outro.logicx", |p, _| {
        let v = p.arrangement.iter().position(|a| a.2 == "Verse").unwrap();
        p.arrangement[v].2 = "Verse 1".into();
        p.arrangement.push((24 * BAR, 4 * BAR, "Outro".into()));
    });
    let names: Vec<String> = open(&q).arrangement.iter().map(|a| a.2.clone()).collect();
    assert!(names.contains(&"Verse 1".into()) && names.contains(&"Outro".into()), "{names:?}");

    // Q10 new MIDI region
    let q = make(&sm, &out, e02, "Q10-E02-new-midi-region-bar9.logicx", |p, _| {
        let t = p.tracks.iter().position(|t| !t.regions.is_empty()).unwrap();
        let mut r = p.tracks[t].regions[0].clone();
        r.source = None;
        r.origin = None;
        r.name = "Drawn".into();
        r.start = 8 * BAR;
        r.length = BAR;
        r.notes = vec![lg_core::events::Note { channel: 0, pitch: 72, velocity: 100, pos: 8 * BAR + 480, len: 480, muted: false }];
        r.props = Default::default();
        r.props.transpose = 2;
        p.tracks[t].regions.push(r);
    });
    let b = open(&q);
    let d = b.tracks.iter().flat_map(|t| &t.regions).find(|r| r.name == "Drawn").expect("Q10 back");
    assert_eq!((d.start, d.notes.len(), d.props.transpose), (8 * BAR, 1, 2));

    // Q11a copy of the project's own audio file region at bar 21 with a fade-in
    let q = make(&sm, &out, r01, "Q11a-R01-audio-region-copy-bar21.logicx", |p, _| {
        let t = p.tracks.iter().position(|t| t.regions.iter().any(|r| r.audio.is_some())).unwrap();
        let mut c = p.tracks[t].regions.iter().find(|r| r.audio.is_some()).unwrap().clone();
        c.source = None;
        c.start = 20 * BAR;
        c.name = "composite copy".into();
        c.props.fade_in = (250, 0);
        p.tracks[t].regions.push(c);
    });
    let b = open(&q);
    let c = b.tracks.iter().flat_map(|t| &t.regions).find(|r| r.name == "composite copy").expect("Q11a back");
    assert_eq!((c.start, c.props.fade_in.0), (20 * BAR, 250));

    // Q11b a recorded WAV in Media/Audio Files, placed at bar 21
    let q = make(&sm, &out, r01, "Q11b-R01-recorded-wav-bar21.logicx", |p, pkg| {
        let f = pkg.join("Media/Audio Files/Audio 1#01.wav");
        wav(&f, 2.0);
        let t = p.tracks.iter().position(|t| t.regions.iter().any(|r| r.audio.is_some())).unwrap();
        let mut rec = p.tracks[t].regions.iter().find(|r| r.audio.is_some()).unwrap().clone();
        rec.source = None;
        rec.name = "Audio 1#01".into();
        rec.start = 20 * BAR;
        rec.length = (2.0 * 960.0 * p.tempo / 60.0) as u32; // 2 s in ticks
        rec.props = Default::default();
        rec.audio = Some(project::AudioRef { file: f, seconds: 2.0 });
        p.tracks[t].regions.push(rec);
    });
    let b = open(&q);
    let n = b.tracks.iter().flat_map(|t| &t.regions).find(|r| r.name == "Audio 1#01").expect("Q11b back");
    assert!(n.start == 20 * BAR && n.audio.as_ref().unwrap().file.ends_with("Audio 1#01.wav"));

    // Q12 trims and fades
    let q = make(&sm, &out, r01, "Q12-R01-audio-trim-fades.logicx", |p, _| {
        let sr = p.sample_rate;
        let r = p.tracks.iter_mut().flat_map(|t| t.regions.iter_mut()).find(|r| r.audio.is_some()).unwrap();
        println!("Q12 '{}' was start {} len {} fades {:?} {:?} offset {} (rate {sr})", r.name, r.start, r.length, r.props.fade_in, r.props.fade_out, r.props.audio_offset);
        r.props.audio_offset += sr;
        r.length -= 960;
        r.props.fade_in = (250, -10);
        r.props.fade_out = (0, 0);
    });
    let b = open(&q);
    let r = b.tracks.iter().flat_map(|t| &t.regions).find(|r| r.audio.is_some()).unwrap();
    println!("Q12 back len {} fades {:?} {:?} offset {}", r.length, r.props.fade_in, r.props.fade_out, r.props.audio_offset);
    assert_eq!((r.props.fade_in, r.props.fade_out), ((250, -10), (0, 0)));

    // Q13 new alternative, renamed
    let q13 = out.join("Q13-E24-new-alternative-Bridge-idea.logicx");
    let _ = std::fs::remove_dir_all(&q13);
    package::copy_dir(&sm.join(e24), &q13).unwrap();
    let a0 = package::active(&q13).unwrap();
    let n = package::new_alternative(&q13, &a0.dir, "E24 #1").unwrap();
    package::rename(&q13, n.key, "Bridge idea").unwrap();
    let l = package::list(&q13);
    println!("Q13 {:?} active {:?}", l.iter().map(|a| (a.key, a.name.clone())).collect::<Vec<_>>(), package::active(&q13).map(|a| a.name));
    assert_eq!(package::active(&q13).unwrap().name, "Bridge idea");
    assert!(open(&q13).tracks.len() > 0);

    // Q14 export that alternative as a project
    let q14 = out.join("Q14-E24-Bridge-idea-exported.logicx");
    let _ = std::fs::remove_dir_all(&q14);
    package::export(&q13, n.key, &q14).unwrap();
    println!("Q14 {:?}", package::list(&q14).iter().map(|a| (a.key, a.name.clone())).collect::<Vec<_>>());
    assert!(open(&q14).tracks.len() > 0);

    // Q15 three saves, each backed up first (Auto Backup, 10 kept)
    let q15 = out.join("Q15-E02-three-saves-backups.logicx");
    let _ = std::fs::remove_dir_all(&q15);
    package::copy_dir(&sm.join(e02), &q15).unwrap();
    let alt = package::active(&q15).unwrap().dir;
    let _ = std::fs::remove_dir_all(alt.join("Project File Backups"));
    for k in 1..=3 {
        save_once(&q15, Some(10), |p, _| {
            let t = p.tracks.iter().position(|t| !t.regions.is_empty()).unwrap();
            p.tracks[t].name = format!("Save {k}");
        });
        std::thread::sleep(std::time::Duration::from_millis(1100));
    }
    let bk = package::backups(&alt);
    println!("Q15 backups {:?}", bk.iter().map(|b| b.0.file_name().unwrap().to_string_lossy().into_owned()).collect::<Vec<_>>());
    assert_eq!(bk.len(), 3);
    assert!(open(&q15).tracks.iter().any(|t| t.name == "Save 3"));
    println!("all made");
}
