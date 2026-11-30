//! plugin_rt_d <base.logicx> <work-dir> <out-dir> [per-package]: the round-trip packages of
//! plug-in mapping group D for the Mac.
//!
//! <work-dir> holds floats.tsv (lg-fx's plugin_rt_d_floats example: each plug-in's float block
//! as Studio writes it, every tied parameter set to its nudged value), expected.tsv (what Logic
//! should show for each) and meta.tsv (each plug-in's short name, Audio Unit subtype and
//! version, and the u16 Logic keeps @0x92 of the unit: the plug-in's place in its sorted list).
//!
//! The base is a Logic-made project whose channel strips carry plain effect units (E22, the
//! Drum Machine Designer kit: 24 strips with effects). Each package puts up to `per-package`
//! plug-ins (default 9) in, one per strip: the strip's first effect unit is replaced by the
//! plug-in's unit (Logic's own layout: the old unit's head and UUID kept, its name, code and
//! parameter block those of the new plug-in, the preset "#default.pst"). Nothing else in the
//! project changes. Writes <out-dir>/plugins-d-<n>.logicx and <out-dir>/expected.tsv (package,
//! strip channel, track, slot, plug-in, float, parameter, value, what Logic should show).

use lg_core::chunks;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

struct Meta {
    short: String,
    subtype: u32,
    version: u32,
    id92: u16,
}

fn tsv(p: &Path) -> Vec<Vec<String>> {
    std::fs::read_to_string(p).unwrap_or_else(|e| panic!("{}: {e}", p.display())).lines().skip_while(|l| l.is_empty()).map(|l| l.split('\t').map(String::from).collect()).collect()
}

/// A plug-in unit in Logic's plain layout (the parameter block at 0xB8), built on `orig`.
fn unit(orig: &[u8], m: &Meta, floats: &[f32]) -> Vec<u8> {
    let mut b = orig[..0x78].to_vec();
    // the preset: Logic's default setting (a NUL-padded field from 0x0C to 0x4C)
    b[0x0C..0x4C].fill(0);
    b[0x0C..0x0C + 12].copy_from_slice(b"#default.pst");
    // the slot's power button on
    b[0x70] = 0;
    let mut name = [0u8; 12];
    name[..m.short.len().min(11)].copy_from_slice(&m.short.as_bytes()[..m.short.len().min(11)]);
    b.extend(name);
    b.extend(b"GAME");
    b.extend(m.version.to_le_bytes());
    b.extend(m.subtype.to_le_bytes());
    let count = floats.len() as u32 + 1;
    let size = 24 + 4 * count;
    let mut h = vec![0u8; 0x28];
    h[2..4].copy_from_slice(&m.id92.to_le_bytes());
    h[8..12].copy_from_slice(&size.to_le_bytes());
    h[12..16].copy_from_slice(&2u32.to_le_bytes());
    h[0x1C..0x20].copy_from_slice(&size.to_le_bytes());
    // (stompboxes: their number in the first and last byte; the others 1)
    let w = if m.version > 0 { m.version | (m.version << 24) } else { 1 };
    h[0x20..0x24].copy_from_slice(&w.to_le_bytes());
    h[0x24..0x28].copy_from_slice(&count.to_le_bytes());
    b.extend(h);
    b.extend(b"GAMETSPP");
    b.extend(m.subtype.to_le_bytes());
    b.extend(0u32.to_le_bytes());
    for v in floats {
        b.extend(v.to_le_bytes());
    }
    // the old unit's UUID and closing word
    b.extend(&orig[orig.len() - 20..]);
    b
}

fn copy_dir(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for e in std::fs::read_dir(from).unwrap().flatten() {
        let (s, d) = (e.path(), to.join(e.file_name()));
        if s.is_dir() {
            copy_dir(&s, &d);
        } else {
            std::fs::copy(&s, &d).unwrap();
        }
    }
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    if a.len() < 4 {
        eprintln!("plugin_rt_d <base.logicx> <work-dir> <out-dir> [per-package]");
        std::process::exit(2);
    }
    let (base, work, out) = (PathBuf::from(&a[1]), PathBuf::from(&a[2]), PathBuf::from(&a[3]));
    let per: usize = a.get(4).and_then(|s| s.parse().ok()).unwrap_or(9);
    let data = std::fs::read(base.join("Alternatives/000/ProjectData")).expect("base ProjectData");
    let proj = lg_core::project::read_project_data(&data).expect("base project");
    let meta: std::collections::HashMap<String, Meta> = tsv(&work.join("meta.tsv"))
        .into_iter()
        .skip(1)
        .filter(|c| c.len() >= 5 && !c[2].is_empty())
        .map(|c| (c[0].clone(), Meta { short: c[1].clone(), subtype: c[2].parse().unwrap(), version: c[3].parse().unwrap(), id92: c[4].parse().unwrap() }))
        .collect();
    let floats: Vec<(String, Vec<f32>)> = tsv(&work.join("floats.tsv"))
        .into_iter()
        .filter(|c| c.len() >= 3)
        .map(|c| (c[0].clone(), c[2].split(' ').filter(|s| !s.is_empty()).map(|h| f32::from_bits(u32::from_str_radix(h, 16).unwrap())).collect()))
        .collect();
    let expected = tsv(&work.join("expected.tsv"));
    let (plugs, skipped): (Vec<_>, Vec<_>) = floats.into_iter().partition(|(n, _)| meta.contains_key(n));
    for (n, _) in &skipped {
        eprintln!("skipped {n}: no Audio Unit code in the inventory");
    }
    // the strips' first plain effect unit (an instrument-free GAME unit with its block at 0xB8)
    let cs = chunks::walk(&data).unwrap();
    let mut slots: Vec<(usize, u32, u32, String)> = Vec::new();
    let mut seen = std::collections::HashSet::new();
    let instruments = ["Klopfgeist", "E-Piano", "ES2", "Retro Synth", "Drum Synth", "Alchemy", "Sampler", "Q-Sampler", "Drum Kit", "Studio Bass", "Piano"];
    for (i, c) in cs.iter().enumerate() {
        let pl = c.payload;
        if !c.is("AuCU") || pl.len() < 0xE0 || &pl[0x84..0x88] != b"GAME" || &pl[0xB8..0xC0] != b"GAMETSPP" {
            continue;
        }
        let name = String::from_utf8_lossy(pl[0x78..0x84].split(|b| *b == 0).next().unwrap_or(&[])).into_owned();
        let ch = c.u32_at(12).unwrap_or(0) >> 16;
        if instruments.contains(&name.as_str()) || !seen.insert(ch) {
            continue;
        }
        slots.push((i, ch, c.u32_at(16).unwrap_or(0) >> 16, name));
    }
    let track_of = |ch: u32| proj.tracks.iter().find(|t| t.channel == ch).map(|t| t.name.clone()).or_else(|| proj.mixer.strips.iter().find(|s| s.plugins.iter().any(|u| u.channel == ch)).map(|s| s.name.clone())).unwrap_or_default();
    let per = per.min(slots.len());
    std::fs::create_dir_all(&out).unwrap();
    let mut rows = String::from("package\tchannel\ttrack\tslot (raw)\treplaced\tplugin\tfloat\tparameter\tvalue\tLogic shows\tvia\n");
    for (k, group) in plugs.chunks(per).enumerate() {
        let pkg = format!("plugins-d-{}.logicx", k + 1);
        let mut repl: std::collections::HashMap<usize, Vec<u8>> = std::collections::HashMap::new();
        for ((name, fl), (ci, ch, slot, old)) in group.iter().zip(&slots) {
            repl.insert(*ci, unit(cs[*ci].payload, &meta[name], fl));
            for e in expected.iter().filter(|e| e.first() == Some(name)) {
                let _ = writeln!(rows, "{pkg}\t{ch}\t{}\t{slot}\t{old}\t{}", track_of(*ch), e.join("\t"));
            }
        }
        let mut pd = data[..24].to_vec();
        for (i, c) in cs.iter().enumerate() {
            match repl.get(&i) {
                Some(p) => {
                    let mut h = c.raw[..36].to_vec();
                    h[28..36].copy_from_slice(&(p.len() as u64).to_le_bytes());
                    pd.extend(h);
                    pd.extend(p);
                }
                None => pd.extend(c.raw),
            }
        }
        let n = (pd.len() - 24) as u32;
        pd[0x10..0x14].copy_from_slice(&n.to_le_bytes());
        // (it reads back: every replaced unit with its name and floats)
        let pcs = chunks::walk(&pd).expect("package chunks");
        for ((name, fl), (ci, ..)) in group.iter().zip(&slots) {
            let u = lg_core::plugin::read_unit(pcs[*ci].payload).expect("unit");
            assert_eq!(u.name, meta[name].short, "{name}");
            assert_eq!(u.preset, "#default.pst", "{name}");
            assert!(u.params.len() > fl.len() && u.params.iter().zip(fl).all(|(a, b)| a.to_bits() == b.to_bits()), "{name}: {} floats read", u.params.len());
        }
        let back = lg_core::project::read_project_data(&pd).expect("package reads back");
        let units: usize = back.tracks.iter().map(|t| t.plugins.len()).sum::<usize>() + back.mixer.strips.iter().map(|s| s.plugins.len()).sum::<usize>();
        let dir = out.join(&pkg);
        let _ = std::fs::remove_dir_all(&dir);
        copy_dir(&base, &dir);
        std::fs::write(dir.join("Alternatives/000/ProjectData"), &pd).unwrap();
        eprintln!("{pkg}: {} plug-ins ({units} units read back)", group.len());
    }
    std::fs::write(out.join("expected.tsv"), rows).unwrap();
}
