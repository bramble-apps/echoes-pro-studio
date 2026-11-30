//! Logic's saved floats <-> Studio's instrument parameters, against the R9 maps verified on the
//! Mac (each control nudged in Logic 13, the project saved, the float that changed recorded:
//! plugins/maps-R9, compiled into data/logic_maps_inst.tsv by data/maps_to_tsv_inst.py).

use std::collections::BTreeMap;

use lg_dsp::logicmap::Tie;

const MAPS: &str = include_str!("data/logic_maps_inst.tsv");

#[derive(Default)]
struct Map {
    len: usize,
    defaults: Vec<(usize, f32)>,
    tied: Vec<(usize, String, String, f32, f32, String)>,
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
            "T" => m.tied.push((f[2].parse().unwrap(), f[3].to_string(), f[4].to_string(), f[5].parse().unwrap(), f[6].parse().unwrap(), f[7].to_string())),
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

/// Each instrument's table (lg_synth::logic_ties); None: its parameter ids are Logic's float
/// indices (the block written back as the parameters at their ids, the app's floats_of).
fn table(name: &str) -> Option<&'static [Tie]> {
    use lg_synth::logic_ties as t;
    Some(match name {
        "Klopfgeist" => t::KLOPFGEIST,
        "Drum Synth" => t::DRUM_SYNTH,
        "Studio Piano" => t::STUDIO_PIANO,
        "Studio Strings" => t::STUDIO_STRINGS,
        "Studio Horns" => t::STUDIO_HORNS,
        "Studio Bass" => t::STUDIO_BASS,
        "Vintage Mellotron" => t::MELLOTRON,
        "Vintage Electric Piano" => t::EP,
        "Vintage Clav" => t::CLAV,
        "ES E" => t::ES_E,
        "ES M" => t::ES_M,
        "ES P" => t::ES_P,
        "ES1" => t::ES1,
        "EFM1" => t::EFM1,
        "EVOC 20 PolySynth" => t::EVOC_PS,
        "Retro Synth" => t::RETRO,
        "ES2" => t::ES2,
        "Vintage B3 Organ" => t::B3,
        "Sculpture" => t::SCULPTURE,
        "Ultrabeat" => t::ULTRABEAT,
        _ => return None,
    })
}

/// What a save writes: the unit's own block, else the parameters at their ids over `base`.
fn saved(ins: &dyn lg_dsp::Instrument, base: &[f32]) -> Vec<f32> {
    if let Some(f) = ins.logic_floats(base) {
        return f;
    }
    let mut f = base.to_vec();
    for p in ins.params() {
        if (p.id as usize) < f.len() {
            f[p.id as usize] = ins.get(p.id);
        }
    }
    f
}

/// Edits whose Logic value Studio's control can't hold (Studio's shortest envelope time is
/// 1 ms): a save writes Studio's nearest value.
const OUTSIDE: &[(&str, usize)] = &[
    ("EFM1", 29),  // Mod Env Attack 0.033 ms
    ("EFM1", 40),  // Vol Env Attack 0.48 ms
    ("ES1", 9),    // Attack 0.797 ms
    ("ES P", 14),  // Attack 0 / 0.384 ms
];

fn same_bits(a: &[f32], b: &[f32]) -> Option<usize> {
    if a.len() != b.len() {
        return Some(usize::MAX);
    }
    a.iter().zip(b).position(|(x, y)| x.to_bits() != y.to_bits())
}

/// Logic floats -> Studio -> floats, bit for bit, for one instrument: the default block, the
/// block with every tied control nudged, the default again; then each tied control edited in
/// Studio to the nudged value (and back) writes Logic's nudged (default) float and leaves every
/// other float alone. Returns the problems and (mapped, kept, outside).
fn check(name: &str) -> (Vec<String>, (usize, usize, usize)) {
    let all = maps();
    let m = all.get(name).unwrap_or_else(|| panic!("{name}: no map"));
    let mut bad = Vec::new();
    let mut outside = 0;
    let mut ins = lg_synth::by_logic_name(name, 48000.0).unwrap_or_else(|| panic!("{name}: no stand-in"));
    let ids: Vec<u32> = ins.params().iter().map(|p| p.id).collect();
    let tied: Vec<usize> = m.tied.iter().map(|t| t.0).collect();
    // (the ties: each a tied float, each Studio parameter once)
    let ties: Vec<Tie> = match table(name) {
        Some(t) => t.to_vec(),
        None => m.tied.iter().filter(|t| ids.contains(&(t.0 as u32))).map(|t| lg_dsp::logicmap::same(t.0, t.0 as u32)).collect(),
    };
    for (k, t) in ties.iter().enumerate() {
        if !tied.contains(&t.at) && !(name == "Vintage Electric Piano" && lg_synth::logic_ties::EP_BY_ORDER.contains(&t.at)) {
            bad.push(format!("{name}: float {} isn't tied in the map", t.at));
        }
        if !ids.contains(&t.id) {
            bad.push(format!("{name}: no parameter {}", t.id));
        }
        if ties[..k].iter().any(|u| u.id == t.id || u.at == t.at) {
            bad.push(format!("{name}: float {} / parameter {} twice", t.at, t.id));
        }
    }
    let mapped = m.tied.iter().filter(|t| ties.iter().any(|u| u.at == t.0)).count();
    let (a, b) = blocks(m);
    for (what, blk) in [("default", &a), ("nudged", &b), ("default again", &a)] {
        ins.load_floats(blk);
        if let Some(i) = same_bits(blk, &saved(ins.as_ref(), blk)) {
            bad.push(format!("{name} ({what}): float {i} doesn't come back"));
        }
    }
    // (an edit in Studio to Logic's other value)
    for t in &ties {
        for (from, to) in [(&a, &b), (&b, &a)] {
            let mut there = lg_synth::by_logic_name(name, 48000.0).unwrap();
            there.load_floats(to);
            let v = there.get(t.id);
            let mut ins = lg_synth::by_logic_name(name, 48000.0).unwrap();
            ins.load_floats(from);
            ins.set(t.id, v);
            let out = saved(ins.as_ref(), from);
            let mut want = from.clone();
            want[t.at] = to[t.at];
            if out[t.at].to_bits() != to[t.at].to_bits() {
                if OUTSIDE.contains(&(name, t.at)) {
                    outside += 1;
                } else {
                    bad.push(format!("{name}: float {} edited to {} (Studio {v}) saves as {}", t.at, to[t.at], out[t.at]));
                }
                want[t.at] = out[t.at];
            }
            if let Some(i) = same_bits(&want, &out) {
                bad.push(format!("{name}: editing float {} also wrote float {i}", t.at));
            }
        }
    }
    (bad, (mapped, m.tied.len() - mapped, outside))
}

macro_rules! per_instrument {
    ($($f:ident => $n:literal),* $(,)?) => {
        $(
            #[test]
            fn $f() {
                let (bad, (mapped, kept, _)) = check($n);
                assert!(bad.is_empty(), "{}", bad.join("\n"));
                eprintln!("{}: {mapped} tied floats mapped both ways, {kept} kept as Logic saved them", $n);
            }
        )*
        /// Every instrument of the maps has its test above.
        const LISTED: &[&str] = &[$($n),*];
    };
}

per_instrument! {
    drum_synth => "Drum Synth",
    efm1 => "EFM1",
    es_e => "ES E",
    es_m => "ES M",
    es_p => "ES P",
    es1 => "ES1",
    es2 => "ES2",
    evoc_ps => "EVOC 20 PolySynth",
    klopfgeist => "Klopfgeist",
    retro_synth => "Retro Synth",
    sculpture => "Sculpture",
    studio_bass => "Studio Bass",
    studio_horns => "Studio Horns",
    studio_piano => "Studio Piano",
    studio_strings => "Studio Strings",
    test_oscillator => "Test Oscillator",
    ultrabeat => "Ultrabeat",
    vintage_b3 => "Vintage B3 Organ",
    vintage_clav => "Vintage Clav",
    vintage_ep => "Vintage Electric Piano",
    vintage_mellotron => "Vintage Mellotron",
}

/// The totals (`-- --nocapture` prints them).
#[test]
fn totals() {
    let (mut mapped, mut kept, mut outside) = (0, 0, 0);
    for n in LISTED {
        let (_, (a, b, c)) = check(n);
        mapped += a;
        kept += b;
        outside += c;
    }
    eprintln!("{mapped} tied floats mapped both ways, {kept} kept as Logic saved them, {outside} edits outside Studio's range");
    assert_eq!(outside, 2 * OUTSIDE.len() - 3);
}

#[test]
fn every_instrument_is_mapped() {
    let m = maps();
    assert_eq!(m.len(), 21);
    for n in m.keys() {
        assert!(LISTED.contains(&n.as_str()), "{n}: no test");
        assert!(lg_synth::by_logic_name(n, 48000.0).is_some(), "{n}");
    }
}

/// `cargo test --release -p lg-synth --test logic_maps_inst dump -- --ignored --nocapture`
#[test]
#[ignore]
fn dump() {
    for (name, m) in maps() {
        println!("=== {name} (block {})", m.len);
        for t in &m.tied {
            println!("  L {:>4} {:<32} {:>10} -> {:<10} {:<7} {}", t.0, t.1, t.3, t.4, t.2, t.5);
        }
        if let Some(ins) = lg_synth::synthesized_by_logic_name(&name, 48000.0) {
            for p in ins.params() {
                println!("  S {:>4} {:<32} {}..{} d={} {:?}{}", p.id, p.name, p.min, p.max, p.default, p.unit, if p.choices.is_empty() { String::new() } else { format!(" {:?}", p.choices) });
            }
        } else {
            println!("  (no stand-in)");
        }
    }
}
