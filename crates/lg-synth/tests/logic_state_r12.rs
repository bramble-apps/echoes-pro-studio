//! R12 Alchemy samples (plugins/state-R12; the plain-text preset, shortened to the lines each test needs under tests/data/r12 -
//! plug-in state, not songs): Filter 1's 39 types, the 17 effect types with their moved knobs, and the mod sources routed to
//! Filter 1 Cutoff. An unedited resave is byte-identical; an edit writes Logic's text.

use lg_dsp::Instrument;
use lg_synth::alchemy_filter::FILTER_TYPES;
use lg_synth::alchemy_fx as fx;
use lg_synth::alchemy_mod as am;
use lg_synth::logic_fx_map::TABLE;
use lg_synth::logic_state::{apply, Kind, LogicState};

fn data(name: &str) -> String {
    let b = std::fs::read(format!("{}/tests/data/r12/{name}", env!("CARGO_MANIFEST_DIR"))).unwrap();
    b.iter().map(|&c| c as char).collect() // (latin-1: the default's trailing bytes stay as they are)
}

fn bytes(s: &str) -> Vec<u8> {
    s.chars().map(|c| c as u32 as u8).collect()
}

fn alch(state: &str) -> (Box<dyn Instrument>, LogicState) {
    let mut k = lg_synth::by_logic_name("Alchemy", 48000.0).unwrap();
    let ls = apply(k.as_mut(), Kind::Alchemy, &bytes(state));
    (k, ls)
}

fn saved(k: &dyn Instrument, ls: &LogicState, base: &str) -> String {
    bytes(base).iter().for_each(|_| ());
    let o = ls.save(&bytes(base), |id| k.get(id));
    o.iter().map(|&c| c as char).collect()
}

/// The default with an effect block in Main slot 1.
fn with_fx(block: &str) -> String {
    let d = data("default.txt");
    let d = d.replacen("Slt1On = 0", "Slt1On = 1", 1);
    d.replacen("NumEffects = 0\r\n", &format!("NumEffects = 1\r\n{block}"), 1)
}

/// The default with one more block on Filter 1 Cutoff.
fn with_mod(ty: u32, id: u32) -> String {
    let d = data("default.txt");
    d.replacen(
        "F1Cut = 1.0000 0.0000 1\r\n  Type = 9\r\n  Id = 2\r\n  ModMap = 0\r\n  Depth = 0.8000\r\n",
        &format!("F1Cut = 1.0000 0.0000 2\r\n  Type = 9\r\n  Id = 2\r\n  ModMap = 0\r\n  Depth = 0.8000\r\n  Type = {ty}\r\n  Id = {id}\r\n  ModMap = 0\r\n  Depth = 0.2850\r\n"),
        1,
    )
}

fn route_of(k: &dyn Instrument, target: u32, kind: u32, idx: usize) -> Option<usize> {
    (0..am::ROUTES).find(|&r| k.get(am::route(r, am::RT_TARGET)) as u32 == target && am::decode(k.get(am::route(r, am::RT_SRC))) == (kind, idx))
}

#[test]
fn filter1_all_39_types() {
    // Logic's menu order (R12 samples 001..039) -> the Studio filter it plays
    let want = [
        "LP 12dB Smooth", "LP 12dB Edgy", "LP 12dB Rich", "LP 12dB Sharp", "LP 12dB Clean", "LP 12dB Gritty", "LP 24dB Edgy", "LP 24dB Rich", "LP 60dB Clean",
        "BP 6dB Clean", "BP 12dB Edgy", "BP 24dB Rich", "BP 6dB Clean", "BP 6dB Clean", "BP 12dB Gritty", "BP 12dB Edgy", "BP 24dB Rich",
        "HP 24dB Smooth", "HP 12dB Edgy", "HP 24dB Edgy", "HP 6dB Clean", "HP 12dB Clean", "HP 12dB Gritty", "HP 24dB Edgy", "HP 24dB Edgy", "HP 60dB Clean",
        "Bitcrusher", "Comb PM", "Comb Neg", "Comb Pos", "Compressor", "FM", "Formant", "Mech", "Notch", "Peaking", "RingMod", "Tube", "Downsample",
    ];
    let d = data("default.txt");
    for (i, w) in want.iter().enumerate() {
        let s = d.replacen("F1Type = 0\r\n", &format!("F1Type = {i}\r\n"), 1);
        let (k, ls) = alch(&s);
        assert_eq!(FILTER_TYPES[k.get(365) as usize], *w, "F1Type {i}");
        assert_eq!(saved(k.as_ref(), &ls, &s), s, "F1Type {i}: unedited resave");
        // an edit writes Logic's index (the types with an exact Logic name come back as themselves)
        let (mut k0, ls0) = alch(&d);
        k0.set(365, k.get(365));
        let out = saved(k0.as_ref(), &ls0, &d);
        let back: usize = out.split("F1Type = ").nth(1).unwrap().split("\r\n").next().unwrap().parse().unwrap();
        let (k2, _) = alch(&out);
        assert_eq!(k2.get(365), k.get(365), "F1Type {i}: written index {back} reads back");
    }
    // the second main filter and the sources use the same map
    let s = d.replacen("F2Type = 0\r\n", "F2Type = 6\r\n", 1);
    let (k, _) = alch(&s);
    assert_eq!(FILTER_TYPES[k.get(368) as usize], "LP 24dB Edgy");
}

#[test]
fn effects_17_types_and_knobs() {
    assert_eq!(TABLE.len(), 17);
    for t in TABLE {
        let (a, b) = (data(&format!("fx{:02}-a.txt", t.logic)), data(&format!("fx{:02}-b.txt", t.logic)));
        let (sa, sb) = (with_fx(&a), with_fx(&b));
        let (k, ls) = alch(&sa);
        assert_eq!(k.get(fx::id(0, 0, 0)) as u32, t.studio, "type {}", t.logic);
        assert_eq!(k.get(fx::id(0, 0, 1)), 1.0);
        assert_eq!(saved(k.as_ref(), &ls, &sa), sa, "fx {}: unedited resave", t.logic);
        // the two moved knobs
        let moved: Vec<(&str, &str)> = a.lines().zip(b.lines()).filter(|(x, y)| x != y).map(|(_, y)| y.split_once(" = ").unwrap()).collect();
        assert_eq!(moved.len(), (t.auto as usize).min(2), "fx {}", t.logic);
        let (kb, _) = alch(&sb);
        let (mut ke, lse) = alch(&sa);
        for (key, val) in &moved {
            let p = t.params.iter().find(|p| p.key == *key).unwrap();
            assert!(p.kind > 0, "fx {}: {key} is not mapped", t.logic);
            let id = fx::id(0, 0, 2 + p.knob as u32);
            let v: f32 = val.trim().parse().unwrap();
            if p.kind == 1 {
                assert!((kb.get(id) - v).abs() < 1e-5, "fx {}: {key} reads {} want {v}", t.logic, kb.get(id));
            }
            assert_ne!(kb.get(id).to_bits(), k.get(id).to_bits(), "fx {}: {key} did not move", t.logic);
            ke.set(id, kb.get(id));
        }
        assert_eq!(saved(ke.as_ref(), &lse, &sa), sb, "fx {}: edit writes Logic's text", t.logic);
    }
}

#[test]
fn effect_added_and_retyped() {
    let d = data("default.txt");
    let (mut k, ls) = alch(&d);
    k.set(fx::id(0, 0, 0), 16.0); // Distortion
    k.set(fx::id(0, 0, 1), 1.0);
    let out = saved(k.as_ref(), &ls, &d);
    assert!(out.contains("NumEffects = 1\r\nEffectRack = 0\r\nEffectSlot = 0\r\nEffectType = 4\r\n"));
    assert!(out.contains("DisCrush = ") && out.contains("DsPrGain = "));
    let (k2, _) = alch(&out);
    assert_eq!(k2.get(fx::id(0, 0, 0)), 16.0);
    // retype Delay -> Phaser in place
    let s = with_fx(&data("fx01-a.txt"));
    let (mut k, ls) = alch(&s);
    k.set(fx::id(0, 0, 0), 6.0);
    let out = saved(k.as_ref(), &ls, &s);
    assert!(out.contains("EffectType = 20\r\n") && out.contains("PhaPoles = ") && !out.contains("DelMix"));
}

#[test]
fn mod_sources_to_filter1_cutoff() {
    // (Type, Id) -> (kind, index)
    let cases: &[(u32, u32, u32, usize)] = &[
        (2, 0, am::K_AHD, 0), (3, 0, am::K_MSEG, 0), (4, 0, am::K_SEQ, 0),
        (5, 1, am::K_NOTE, 2), (5, 2, am::K_NOTE, 1), (5, 3, am::K_NOTE, 3), (5, 4, am::K_NOTE, 4), (5, 5, am::K_NOTE, 5), (5, 6, am::K_NOTE, 6), (5, 7, am::K_NOTE, 7),
        (5, 8, am::K_NOTE, 11), (5, 9, am::K_NOTE, 12), (5, 10, am::K_NOTE, 13), (5, 11, am::K_NOTE, 14),
        (6, 0, am::K_PERF, 0), (6, 7, am::K_PERF, 7), (6, 8, am::K_PERF, 8), (6, 11, am::K_PERF, 11),
        (7, 7, am::K_ENVF, 0),
        (5, 15, am::K_MIDI, 0), (6, 16, am::K_MIDI, 1), (6, 12, am::K_PERF, 12),
        (9, 0, am::K_MIDI, 2), (9, 1, am::K_MIDI, 3), (9, 3, am::K_MIDI, 5),
    ];
    for &(ty, id, kind, idx) in cases {
        let s = with_mod(ty, id);
        let (k, ls) = alch(&s);
        let r = route_of(k.as_ref(), 85, kind, idx).unwrap_or_else(|| panic!("Type {ty} Id {id}: no route"));
        assert!((k.get(am::route(r, am::RT_DEPTH)) + 0.43).abs() < 1e-4, "Type {ty} Id {id}: depth");
        assert_eq!(saved(k.as_ref(), &ls, &s), s, "Type {ty} Id {id}: unedited resave");
        // an edit of its depth writes Logic's text (and its Type / Id come back as they were)
        let (mut k, ls) = alch(&s);
        k.set(am::route(r, am::RT_DEPTH), 0.0);
        let out = saved(k.as_ref(), &ls, &s);
        assert_eq!(out, s.replacen("Depth = 0.2850", "Depth = 0.5000", 1), "Type {ty} Id {id}: depth edit");
    }
    // Amp <- Velocity (default) is Studio's own velocity response, not a route; the text keeps it
    let d = data("default.txt");
    let (k, ls) = alch(&d);
    assert!(route_of(k.as_ref(), 94, am::K_NOTE, 0).is_none());
    assert_eq!(saved(k.as_ref(), &ls, &d), d);
    // a new route writes a block of Logic's Type / Id
    let (mut k, ls) = alch(&d);
    let r = (0..am::ROUTES).find(|&r| k.get(am::route(r, am::RT_TARGET)) == 0.0).unwrap();
    k.set(am::route(r, am::RT_TARGET), 85.0);
    k.set(am::route(r, am::RT_SRC), am::code(am::K_PERF, 2));
    k.set(am::route(r, am::RT_ON), 1.0);
    k.set(am::route(r, am::RT_DEPTH), -0.43);
    let out = saved(k.as_ref(), &ls, &d);
    assert!(out.contains("F1Cut = 1.0000 0.0000 2\r\n  Type = 9\r\n  Id = 2\r\n  ModMap = 0\r\n  Depth = 0.8000\r\n  Type = 6\r\n  Id = 2\r\n  ModMap = 0\r\n  Depth = 0.2850\r\n"));
}

#[test]
fn modmap_stays_text_only() {
    // ModMap (Type 10) has no Studio source: no route, and the text survives a resave
    let s = with_mod(10, 0);
    let (k, ls) = alch(&s);
    let on85 = (0..am::ROUTES).filter(|&r| k.get(am::route(r, am::RT_TARGET)) as u32 == 85).count();
    assert_eq!(on85, 1, "only the default Ctrl C route");
    assert_eq!(saved(k.as_ref(), &ls, &s), s);
}

#[test]
fn arp_modes_all_7() {
    // Logic's ArpMode slider values where each mode is first seen (Up .1, Down .25, Up/Down .4, Down/Up .5, As Played .65, Random .8, Chord .95) -> Studio's modes
    let d = data("default.txt");
    for (i, v) in [(1, "0.1000"), (2, "0.2500"), (3, "0.4000"), (4, "0.5000"), (5, "0.6500"), (6, "0.8000"), (7, "0.9500")] {
        let s = d.replacen("ArpMode = 0.0000", &format!("ArpMode = {v}"), 1);
        let (k, ls) = alch(&s);
        assert_eq!(k.get(lg_synth::alchemy_arp::MODE).round() as usize, i, "ArpMode {v}");
        assert_eq!(saved(k.as_ref(), &ls, &s), s, "unedited resave {v}");
        // an edit writes mode/7 (Logic's own menu value, as R11's 0.1429 for Up)
        let (mut k, ls) = alch(&s);
        k.set(lg_synth::alchemy_arp::MODE, 3.0);
        assert!(saved(k.as_ref(), &ls, &s).contains("ArpMode = 0.4286"), "edit from {v}");
    }
}
