//! Passthrough packages (W80, W81): a Logic-13 sample holding something Studio doesn't model (a
//! third-party AU, Dolby Atmos settings) with an unrelated edit made by Studio (the first MIDI
//! region one bar later, tempo 110), checking that every chunk the edit doesn't touch is byte
//! for byte the input's.
//! `cargo run -p lg-core --example passthrough -- <sample-files dir> <out dir>`; writes the
//! packages and ECHOES-R8.md.

use std::collections::BTreeMap;
use std::path::Path;

fn copy_sample(src: &Path, dest: &Path) {
    let _ = std::fs::remove_dir_all(dest);
    lg_core::package::copy_dir(src, dest).unwrap();
    let _ = std::fs::remove_dir_all(dest.join("Alternatives/000/Project File Backups"));
    let _ = std::fs::remove_file(dest.join("Alternatives/000/WindowImage.jpg"));
    let stem = dest.file_stem().unwrap().to_string_lossy().into_owned();
    lg_core::package::rename(dest, 0, &stem).unwrap();
}

/// Payloads by (tag, id, occurrence).
fn keyed(d: &[u8]) -> BTreeMap<(String, u32, usize), Vec<u8>> {
    let mut n: BTreeMap<(String, u32), usize> = BTreeMap::new();
    let mut out = BTreeMap::new();
    for c in lg_core::chunks::walk(d).unwrap() {
        let k = n.entry((c.tag_str(), c.id)).or_default();
        *k += 1;
        out.insert((c.tag_str(), c.id, *k), c.raw.to_vec());
    }
    out
}

fn main() {
    let mut a = std::env::args().skip(1);
    let samples = std::path::PathBuf::from(a.next().expect("sample-files dir"));
    let out = std::path::PathBuf::from(a.next().unwrap_or_else(|| "pass".into()));
    std::fs::create_dir_all(&out).unwrap();
    let list = [
        ("W80-roli-au-passthrough-region-bar-tempo-110", "N80-third-party-au-roli-studio-drums", "the third-party AU (ROLI Studio Drums) on its track: is the plug-in slot still ROLI Studio Drums (loads, or shows as missing with its name), its settings kept"),
        ("W81-atmos-passthrough-region-bar-tempo-110", "N81-spatial-audio-dolby-atmos-on", "Spatial Audio: is it still Dolby Atmos, 7.1.2 output, 48 kHz (File > Project Settings > Audio / the Atmos plug-in on the master)"),
    ];
    let mut md = String::from("Passthrough (studio-fin-a). Report each as one line in roundtrip/reports/RESULTS-R8.tsv:\n");
    for (name, sample, what) in list {
        let dest = out.join(format!("{name}.logicx"));
        copy_sample(&samples.join(format!("{sample}.logicx")), &dest);
        let altp = dest.join("Alternatives/000");
        let data = std::fs::read(altp.join("ProjectData")).unwrap();
        let mut p = lg_core::project::read_project_data(&data).unwrap();
        let bar = lg_core::project::bar_ticks(p.signature);
        let (ti, ri) = p.tracks.iter().enumerate().find_map(|(t, tr)| tr.regions.iter().position(|r| r.audio.is_none()).map(|r| (t, r))).expect("a MIDI region");
        let r = &mut p.tracks[ti].regions[ri];
        let (rname, from) = (r.name.clone(), r.start);
        r.start += bar;
        for n in &mut r.notes {
            n.pos += bar;
        }
        p.tempo = 110.0;
        p.tempo_map = vec![(0, 110.0)];
        let s = lg_core::save::save(&p, &data).unwrap();
        // every chunk but the edit's own as the input's
        let (b, o) = (keyed(&data), keyed(&s.data));
        let changed: Vec<String> = b.keys().chain(o.keys()).filter(|k| b.get(*k) != o.get(*k)).map(|k| format!("{}:{:#x}#{}", k.0, k.1, k.2)).collect::<std::collections::BTreeSet<_>>().into_iter().collect();
        println!("{name}: track {} region “{rname}” {from} -> {}, left out {:?} {:?}\n  changed: {changed:?}", p.tracks[ti].name, from + bar, s.left_out, s.unsaved);
        std::fs::write(altp.join("ProjectData"), &s.data).unwrap();
        lg_core::save::update_metadata(&altp, &p);
        md.push_str(&format!("- {name}.logicx: {sample} (passthrough) with an unrelated edit by Studio: the first MIDI region (“{rname}” on {}) one bar later, tempo 110 BPM; every other chunk byte for byte Logic's ({} changed: {}). Check {what}; does the region start one bar later and the LCD read 110; any alert?\n", p.tracks[ti].name, changed.len(), changed.join(" ")));
    }
    std::fs::write(out.join("ECHOES-R8.md"), md).unwrap();
}
