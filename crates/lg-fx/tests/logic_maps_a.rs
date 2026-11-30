//! Logic's saved floats <-> Studio's parameters for the first half of the plug-in list (builder
//! A), against the maps verified on the Mac (each control nudged in Logic 13, the project saved,
//! the changed float recorded: plugins/maps-R9 and plugins/verified-maps, compiled into
//! data/logic_maps_a.tsv by tools/maps_to_tsv_a.py).
//!
//! Studio keeps a slot's float block as Logic saved it and writes a parameter back at its id
//! (the app's `floats_of`), so for every plug-in: each tied control is the Studio parameter of
//! that id, a loaded float reads back bit for bit (no scale, no clamp), and load -> floats
//! round-trips the whole block (the floats Studio has no parameter for kept as they were), for
//! the default block and for the block with every nudge Logic made.

use std::collections::BTreeMap;

const MAPS: &str = include_str!("data/logic_maps_a.tsv");

#[derive(Default)]
struct Map {
    len: usize,
    defaults: Vec<(usize, f32)>,
    tied: Vec<(usize, String, String, f32, f32)>,
}

fn maps() -> BTreeMap<String, Map> {
    let mut out: BTreeMap<String, Map> = BTreeMap::new();
    for l in MAPS.lines() {
        let f: Vec<&str> = l.split('\t').collect();
        let m = out.entry(f[1].to_string()).or_default();
        match f[0] {
            "P" => {
                m.len = f[2].parse().unwrap();
                m.defaults = f.get(3).map_or(vec![], |s| s.split(',').filter(|x| !x.is_empty()).map(|x| {
                    let (i, v) = x.split_once(':').unwrap();
                    (i.parse().unwrap(), v.parse().unwrap())
                }).collect());
            }
            "T" => m.tied.push((f[2].parse().unwrap(), f[3].to_string(), f[4].to_string(), f[5].parse().unwrap(), f[6].parse().unwrap())),
            _ => {}
        }
    }
    out
}

/// The block as Logic saved it before the run (tied controls at their start value), and with
/// every tied control nudged.
fn blocks(m: &Map) -> (Vec<f32>, Vec<f32>) {
    let n = m.len.max(m.tied.iter().map(|t| t.0 + 1).max().unwrap_or(0)).max(m.defaults.iter().map(|d| d.0 + 1).max().unwrap_or(0));
    let mut a = vec![0.0f32; n];
    for &(i, v) in &m.defaults {
        a[i] = v;
    }
    for t in &m.tied {
        a[t.0] = t.3;
    }
    let mut b = a.clone();
    for t in &m.tied {
        b[t.0] = t.4;
    }
    (a, b)
}

/// The app's pluginwin::floats_of: the block with each parameter's value at its id.
fn floats_of(fx: &dyn lg_dsp::Effect, base: &[f32]) -> Vec<f32> {
    let mut f = base.to_vec();
    for p in fx.params() {
        let i = p.id as usize;
        if f.len() <= i {
            f.resize(i + 1, 0.0);
        }
        f[i] = fx.get(p.id);
    }
    f
}

fn check(name: &str, fx: &mut dyn lg_dsp::Effect, block: &[f32], what: &str, bad: &mut Vec<String>) {
    fx.load_floats(block);
    let back = floats_of(fx, block);
    for (i, (a, b)) in block.iter().zip(&back).enumerate() {
        if a.to_bits() != b.to_bits() {
            let p = fx.params().iter().find(|p| p.id as usize == i).map_or("?", |p| p.name);
            bad.push(format!("{name} ({what}): float {i} ({p}) {a} -> {b}"));
        }
    }
    // (parameters past Logic's block are Studio's own, ids from 1000: a save writes Logic's
    // block only, writeback's plugins pass)
    // (I/O keeps no float block in Logic: nothing to keep apart)
    if let Some(p) = fx.params().iter().find(|p| (p.id as usize) >= block.len() && p.id < 1000 && !block.is_empty()) {
        bad.push(format!("{name} ({what}): parameter {} “{}” past Logic's {} floats and below 1000", p.id, p.name, block.len()));
    }
}

/// Controls the maps tie that Studio has no parameter for yet (its stand-in works differently or
/// the scale is unknown): their floats are kept as Logic saved them (no parameter writes them).
pub const KEPT_ONLY: &[(&str, usize)] = &[
    ("Beat Breaker", 3),
    ("EVOC 20 Filterbank", 7),
    ("EVOC 20 Filterbank", 11),
    ("EVOC 20 Filterbank", 43),
    ("EVOC 20 Filterbank", 83),
    ("EVOC 20 TrackOscillator", 7),
    ("EVOC 20 TrackOscillator", 11),
    ("EVOC 20 TrackOscillator", 81),
    ("Match EQ", 10),
];

/// Plug-ins Studio runs no stand-in for: a project keeps their floats untouched (the slot's
/// block is written back as read).
pub const PASS_THROUGH: &[&str] = &["BPM Counter", "I/O"];

#[test]
fn logic_floats_round_trip_bit_exact() {
    let mut bad = Vec::new();
    let (mut tied, mut kept) = (0, 0);
    for (name, m) in maps() {
        let Some(mut fx) = lg_fx::by_logic_name(&name, 48000.0) else {
            assert!(PASS_THROUGH.contains(&name.as_str()), "{name}: no stand-in and not listed as pass-through");
            continue;
        };
        for t in &m.tied {
            match fx.params().iter().find(|p| p.id as usize == t.0) {
                None if KEPT_ONLY.contains(&(name.as_str(), t.0)) => kept += 1,
                None => bad.push(format!("{name}: no parameter at float {} ({})", t.0, t.1)),
                Some(p) => {
                    tied += 1;
                    let words = |s: &str| s.to_lowercase().split(|c: char| !c.is_alphanumeric()).filter(|w| w.len() > 2).map(String::from).collect::<Vec<_>>();
                    let (a, b) = (words(&t.1), words(p.name));
                    if !a.is_empty() && !b.is_empty() && !a.iter().any(|w| b.contains(w)) {
                        eprintln!("name check: {name} float {}: Logic “{}”, Studio “{}”", t.0, t.1, p.name);
                    }
                    let (lo, hi) = (p.min.min(p.max), p.max.max(p.min));
                    for v in [t.3, t.4] {
                        if v < lo || v > hi {
                            bad.push(format!("{name}: {} (float {}) {v} outside {}..{} of “{}”", t.1, t.0, p.min, p.max, p.name));
                        }
                    }
                }
            }
        }
        let (a, b) = blocks(&m);
        check(&name, fx.as_mut(), &a, "default", &mut bad);
        check(&name, fx.as_mut(), &b, "nudged", &mut bad);
        // (back to the default after the nudges: nothing left over from the nudged block)
        check(&name, fx.as_mut(), &a, "default again", &mut bad);
    }
    assert!(bad.is_empty(), "{} problems ({tied} tied parameters checked):\n{}", bad.len(), bad.join("\n"));
    assert_eq!(kept, KEPT_ONLY.len());
    eprintln!("{tied} tied parameters mapped both ways, {kept} kept as Logic saved them");
}

#[test]
fn every_plugin_in_group_a_is_mapped() {
    let m = maps();
    for n in ["Adaptive Limiter", "Compressor", "Channel EQ", "ChromaVerb", "Modulation Delay", "Candy Fuzz", "I/O"] {
        assert!(m.contains_key(n), "{n}");
    }
    assert_eq!(m.len(), 53);
}

/// `LG_DUMP=1 cargo test --test logic_maps_a dump -- --ignored`: each plug-in's Logic map beside
/// Studio's parameters (for mapping work).
#[test]
#[ignore]
fn dump() {
    for (name, m) in maps() {
        println!("=== {name} (block {})", m.len);
        for t in &m.tied {
            println!("  L {:>4} {:<32} {:>10} -> {:<10} {}", t.0, t.1, t.3, t.4, t.2);
        }
        if let Some(fx) = lg_fx::by_logic_name(&name, 48000.0) {
            for p in fx.params() {
                println!("  S {:>4} {:<32} {}..{} d={} {:?}{}", p.id, p.name, p.min, p.max, p.default, p.unit, if p.choices.is_empty() { String::new() } else { format!(" {:?}", p.choices) });
            }
        }
    }
}
