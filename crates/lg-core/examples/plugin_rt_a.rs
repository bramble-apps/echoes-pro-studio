//! Round-trip packages for the Mac, plug-ins group A (lg-fx tests/logic_maps_a.rs's list):
//! every Logic-made base project given is copied, each plug-in of the group on it gets every
//! control the verified maps tie (plugins/maps-R9 + verified-maps, compiled into
//! lg-fx/tests/data/logic_maps_a.tsv) set to the value Logic itself showed for the nudge
//! (a distinct, non-default value Logic accepted), and the project is saved as a new .logicx.
//! A TSV beside the packages lists package / track / plug-in / float / parameter / the float
//! written / the value the plug-in window should show, for the Mac to check after opening.
//!
//! `cargo run --release -p lg-core --example plugin_rt_a -- <out dir> <base.logicx>…`
//!
//! The bases are Logic-made projects with the plug-ins already inserted (one per track, ~10 a
//! project, defaults): Studio writes the floats of plug-ins that are there; it can't insert
//! Logic's units from scratch (only the Compressor's default unit is known).

use lg_core::plugin::Plugin;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

struct Tied {
    idx: usize,
    name: String,
    kind: String,
    start: f32,
    nudged: f32,
    shown: String,
}

#[derive(Default)]
struct Map {
    short: String,
    tied: Vec<Tied>,
}

fn maps() -> BTreeMap<String, Map> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../lg-fx/tests/data/logic_maps_a.tsv");
    let text = std::fs::read_to_string(&path).expect("logic_maps_a.tsv");
    let mut out: BTreeMap<String, Map> = BTreeMap::new();
    for l in text.lines() {
        let f: Vec<&str> = l.split('\t').collect();
        let m = out.entry(f[1].to_string()).or_default();
        match f[0] {
            "N" => m.short = f[2].to_string(),
            "T" => m.tied.push(Tied { idx: f[2].parse().unwrap(), name: f[3].into(), kind: f[4].into(), start: f[5].parse().unwrap(), nudged: f[6].parse().unwrap(), shown: f.get(7).unwrap_or(&"").to_string() }),
            _ => {}
        }
    }
    out
}

/// The group's map for a unit's name (Logic's short form in the AuCU, or the full name).
fn map_of<'a>(maps: &'a BTreeMap<String, Map>, name: &str) -> Option<(&'a str, &'a Map)> {
    maps.iter().find(|(full, m)| full.as_str() == name || (m.short == name && m.short != "GAME")).map(|(k, m)| (k.as_str(), m))
}

/// What the window should show for the written value: the number with the unit Logic showed
/// at the start ("20.0 dB" -> "-4.0 dB"), a switch flipped from its start.
fn expected(t: &Tied) -> String {
    if t.kind == "toggle" {
        return format!("switched from “{}” (float {} -> {})", t.shown, t.start, t.nudged);
    }
    let unit = t.shown.trim_start_matches(|c: char| c.is_ascii_digit() || matches!(c, '+' | '-' | '.' | 'e')).trim();
    format!("{} {unit}", t.nudged).trim().to_string()
}

fn copy_base(src: &Path, dest: &Path) {
    let _ = std::fs::remove_dir_all(dest);
    lg_core::package::copy_dir(src, dest).unwrap();
    let _ = std::fs::remove_dir_all(dest.join("Alternatives/000/Project File Backups"));
    let _ = std::fs::remove_file(dest.join("Alternatives/000/WindowImage.jpg"));
    let stem = dest.file_stem().unwrap().to_string_lossy().into_owned();
    lg_core::package::rename(dest, 0, &stem).unwrap();
}

/// Sets the tied controls of the group's plug-ins in `list`; the TSV rows for them.
fn set_all(maps: &BTreeMap<String, Map>, list: &mut [Plugin], package: &str, track: &str, rows: &mut Vec<String>) {
    for u in list.iter_mut() {
        let Some((full, m)) = map_of(maps, &u.name) else { continue };
        for t in m.tied.iter().filter(|t| t.kind != "order") {
            if t.idx >= u.params.len() || t.nudged.to_bits() == t.start.to_bits() {
                continue;
            }
            u.params[t.idx] = t.nudged;
            rows.push(format!("{package}\t{track}\t{full}\t{}\t{}\t{}\t{}", t.idx, t.name, t.nudged, expected(t)));
        }
    }
}

fn main() {
    let mut a = std::env::args().skip(1);
    let out = PathBuf::from(a.next().expect("out dir"));
    let bases: Vec<PathBuf> = a.map(PathBuf::from).collect();
    std::fs::create_dir_all(&out).unwrap();
    let maps = maps();
    let mut rows = vec!["package\ttrack\tplug-in\tfloat\tparameter\twritten\texpected in Logic".to_string()];
    for (k, base) in bases.iter().enumerate() {
        let stem = base.file_stem().unwrap().to_string_lossy().into_owned();
        let package = format!("PA{:02}-{stem}-tied-set", k + 1);
        let dest = out.join(format!("{package}.logicx"));
        // (only bases with one of the group's plug-ins are copied)
        let Ok(head) = std::fs::read(base.join("Alternatives/000/ProjectData")) else { continue };
        let Ok(q) = lg_core::project::read_project_data(&head) else { continue };
        if !q.tracks.iter().flat_map(|t| &t.plugins).chain(q.mixer.strips.iter().flat_map(|s| &s.plugins)).any(|u| map_of(&maps, &u.name).is_some()) {
            continue;
        }
        copy_base(base, &dest);
        let alt = dest.join("Alternatives/000");
        let data = std::fs::read(alt.join("ProjectData")).unwrap();
        let mut p = lg_core::project::read_project_data(&data).unwrap();
        let before = rows.len();
        for t in p.tracks.iter_mut() {
            let name = t.name.clone();
            set_all(&maps, &mut t.plugins, &package, &name, &mut rows);
        }
        // (strips the tracks don't show: auxes, the output)
        let shown: Vec<usize> = p.mixer.track_strip.iter().flatten().copied().collect();
        for (s, st) in p.mixer.strips.iter_mut().enumerate() {
            if !shown.contains(&s) {
                let name = st.name.clone();
                set_all(&maps, &mut st.plugins, &package, &name, &mut rows);
            }
        }
        let n = rows.len() - before;
        if n == 0 {
            println!("{package}: the group's plug-ins on it have no tied control to set; skipped");
            let _ = std::fs::remove_dir_all(&dest);
            continue;
        }
        let s = lg_core::save::save(&p, &data).unwrap();
        std::fs::write(alt.join("ProjectData"), &s.data).unwrap();
        lg_core::save::update_metadata(&alt, &p);
        // read back: every written float is in the saved project
        let back = lg_core::open(&dest).unwrap();
        let all: Vec<&Plugin> = back.tracks.iter().flat_map(|t| &t.plugins).chain(back.mixer.strips.iter().flat_map(|s| &s.plugins)).collect();
        let missing = rows[before..].iter().filter(|r| {
            let f: Vec<&str> = r.split('\t').collect();
            let (idx, v): (usize, f32) = (f[3].parse().unwrap(), f[5].parse().unwrap());
            !all.iter().any(|u| map_of(&maps, &u.name).is_some_and(|(full, _)| full == f[2]) && u.params.get(idx).is_some_and(|x| x.to_bits() == v.to_bits()))
        }).count();
        println!("{package}: {n} parameters set; {missing} not found on reading back; left out {:?}", s.left_out);
    }
    std::fs::write(out.join("plugins-a-expected.tsv"), rows.join("\n") + "\n").unwrap();
    println!("{} rows in {}", rows.len() - 1, out.join("plugins-a-expected.tsv").display());
}
