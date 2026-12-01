//! Alchemy's text preset beyond the one-number-per-control ties of logic_state (R11, plugins/state-R11):
//! the main filters' type, the mod matrix routes (a modulated line's Type / Id / ModMap / Depth blocks),
//! MSEG points, the arpeggiator's step lanes and the effect slots. A load fills Studio's own parameters
//! (the route pool, the MSEG, the arp patterns, the effects rack); a save rewrites only what changed since
//! the load and then fixes the text's length fields, so an untouched state is byte for byte as it was.

use std::collections::HashMap;

use crate::alchemy_arp as arp;
use crate::alchemy_fx as fx;
use crate::alchemy_filter as af;
use crate::logic_fx_map::{P, T, TABLE};
use crate::alchemy_mod as am;
use crate::logic_state::{ties, Kind, Loc};

/// Logic's filter type index (the menu order, R12) -> Studio's (alchemy_filter::FILTER_TYPES) by name. Exact name where Studio has
/// it; otherwise the nearest design of the same shape: LP/BP/HP 6dB Smooth|Edgy|Rich|Sharp -> the closest slope and character.
/// (Logic's 39: LP 12dB Smooth, Edgy, Rich, Sharp, Clean, Gritty, LP 24dB Edgy, Rich, LP 60dB Smooth, BP 6dB x6, BP 12dB Edgy, Rich,
/// HP 12dB Smooth, Edgy, Rich, HP 6dB Sharp, HP 12dB Clean, Gritty, HP 24dB Edgy, Rich, HP 60dB Smooth, Bitcrusher, Comb PM, Neg, Pos,
/// Compressor, FM, Formant, Mech, Notch, Peaking, Ring Mod, Tube, Downsample.)
pub const FILTER_MAP: &[(u32, u32)] = &[
    (0, 10), (1, 0), (2, 7), (3, 9), (4, 3), (5, 6), (6, 1), (7, 8), (8, 5),
    (9, 12), (10, 13), (11, 16), (12, 12), (13, 12), (14, 14), (15, 13), (16, 16),
    (17, 22), (18, 19), (19, 20), (20, 17), (21, 18), (22, 21), (23, 20), (24, 20), (25, 23),
    (26, 31), (27, 29), (28, 28), (29, 27), (30, 35), (31, 36), (32, 26), (33, 33), (34, 24), (35, 25), (36, 30), (37, 34), (38, 32),
];
/// Studio's filter type -> Logic's index (the exact-name entry where there is one; types Logic has no name for take the nearest).
const FILTER_REV: [u32; 39] = [
    1, 6, 4, 4, 7, 8, 5, 2, 7, 3, 0, 0, 13, 15, 14, 9, 16, 20, 21, 18, 23, 22, 17, 25, 34, 35, 32, 29, 28, 27, 36, 26, 38, 33, 37, 30, 31, 0, 13,
];
pub fn filter_to_studio(logic: u32) -> Option<u32> {
    FILTER_MAP.iter().find(|m| m.0 == logic).map(|m| m.1)
}
pub fn filter_to_logic(studio: u32) -> Option<u32> {
    FILTER_REV.get(studio as usize).copied()
}
const FILTERS: [(u32, &str); 2] = [(365, "F1Type"), (368, "F2Type")];
const SEQ_KEYS: [(&str, usize); 8] = [("Amp", arp::S_VEL), ("Tune", arp::S_TUNE), ("Pan", arp::S_PAN), ("Swing", arp::S_SWING), ("Length", arp::S_LEN), ("Tie", arp::S_TIE), ("ArpMod1", arp::S_MOD1), ("ArpMod2", arp::S_MOD2)];
/// Steps read or written per pattern.
const STEPS: usize = 32;
const PATTERNS: usize = 16;

// ---- text helpers --------------------------------------------------------------------------------

fn eol(s: &[u8], from: usize) -> usize {
    s[from.min(s.len())..].iter().position(|&c| c == b'\n').map_or(s.len(), |p| from + p + 1)
}

/// Start offsets of the lines `key = ...`.
fn key_lines(s: &[u8], key: &str) -> Vec<usize> {
    let pat = format!("{key} = ");
    let pat = pat.as_bytes();
    let mut v = Vec::new();
    let mut i = 0;
    while i + pat.len() <= s.len() {
        if (i == 0 || s[i - 1] == b'\n') && &s[i..i + pat.len()] == pat {
            v.push(i);
        }
        i = eol(s, i);
        if i >= s.len() {
            break;
        }
    }
    v
}

fn line_text(s: &[u8], at: usize) -> String {
    String::from_utf8_lossy(&s[at..eol(s, at)]).trim_end().to_string()
}

fn splice(s: &mut Vec<u8>, a: usize, b: usize, new: &[u8]) {
    s.splice(a..b, new.iter().copied());
}

/// After text edits: the 8-byte alignment spaces before the closing 'CHE' tag and the text length at 152.
fn fix_lengths(s: &mut Vec<u8>) {
    let Some(che) = (0..s.len().saturating_sub(4)).rev().find(|&i| &s[i..i + 4] == b"CHE\x1e") else { return };
    let mut t = che;
    while t > 0 && s[t - 1] == b' ' {
        t -= 1;
    }
    s.drain(t..che);
    let pad = (8 - s.len() % 8) % 8;
    s.splice(t..t, std::iter::repeat(b' ').take(pad));
    let l = (s.len() - 192) as u32;
    if s.len() >= 156 {
        s[152..156].copy_from_slice(&l.to_le_bytes());
    }
}

fn nums(line: &str) -> Vec<&str> {
    line.split_once('=').map_or(Vec::new(), |(_, r)| r.split_whitespace().collect())
}

// ---- the mod matrix ---------------------------------------------------------------------------------

/// Logic's Note Property Ids (R12, Type 5) -> Studio's alchemy_mod::NOTE_SOURCES index: Velocity, Key Follow Fixed, Key Follow, Aftertouch,
/// Speed, Held, Flip Flop, Flip Flop 2, Stepped 4, Stepped 8, Stepped 16, Random 1.
const NOTE_MAP: [usize; 12] = [0, 2, 1, 3, 4, 5, 6, 7, 11, 12, 13, 14];
/// Perform (Type 6) Ids 0..11 are Studio's PERF_SOURCES 0..11 (Control 1-8, XYPad 1X, 1Y, 2X, 2Y).
const PERF_N: u32 = 13; // + Mod Attack (Id 12); Mod Wheel (Perform Id 16) and Pitch Bend (Note Property Id 15) are Studio's MIDI sources

/// Logic's modulator Type / Id -> Studio's source (kind, index). R11: Type 1 = LFO n, Type 9 = Ctrl A..D (Id 0..3);
/// R12: Type 2 = AHDSR, 3 = MSEG, 4 = Sequencer (Id n), 5 = Note Property, 6 = Perform, 7 / Id 7 = Envelope Follower
/// (the Arp Sequencer sample read the same Type 7 / Id 7: not told apart); Pitch Bend = 5 / 15 and Mod Wheel = 6 / 16 -> Studio's MIDI sources;
/// Type 10 = ModMap (Id 0..15) has no Studio source. Other types (8 = the arp's own) stay in the text.
fn src_of(ty: u32, id: u32) -> Option<(u32, usize)> {
    match ty {
        1 => Some((am::K_LFO, id as usize)),
        2 => Some((am::K_AHD, id as usize)),
        3 => Some((am::K_MSEG, id as usize)),
        4 => Some((am::K_SEQ, id as usize)),
        5 if id == 15 => Some((am::K_MIDI, 0)),
        6 if id == 16 => Some((am::K_MIDI, 1)),
        5 => NOTE_MAP.get(id as usize).map(|&i| (am::K_NOTE, i)),
        6 if id < PERF_N => Some((am::K_PERF, id as usize)),
        7 if id == 7 => Some((am::K_ENVF, 0)),
        9 if id < 4 => Some((am::K_MIDI, 2 + id as usize)),
        _ => None,
    }
    .filter(|&(_, i)| i < am::N.max(6) || ty == 5)
}

fn type_of(kind: u32, idx: usize) -> Option<(u32, u32)> {
    match kind {
        am::K_LFO => Some((1, idx as u32)),
        am::K_AHD => Some((2, idx as u32)),
        am::K_MSEG => Some((3, idx as u32)),
        am::K_SEQ => Some((4, idx as u32)),
        am::K_NOTE => NOTE_MAP.iter().position(|&n| n == idx).map(|p| (5, p as u32)),
        am::K_PERF if (idx as u32) < PERF_N => Some((6, idx as u32)),
        am::K_ENVF if idx == 0 => Some((7, 7)),
        am::K_MIDI if idx == 0 => Some((5, 15)),
        am::K_MIDI if idx == 1 => Some((6, 16)),
        am::K_MIDI if idx >= 2 => Some((9, idx as u32 - 2)),
        _ => None,
    }
}

/// Amp <- AHDSR 1 at full depth is Studio's own amplitude envelope, and Amp <- Velocity is its own velocity response:
/// neither is a separate route here.
fn builtin(target: u32, kind: u32, idx: usize) -> bool {
    target == 94 && ((kind == am::K_AHD && idx == 0) || (kind == am::K_NOTE && idx == 0))
}

#[derive(Clone, Debug)]
struct Blk {
    ty: u32,
    id: u32,
    mm: u32,
    depth: f64,
    raw: String,
}

struct KeyTie {
    key: &'static str,
    n: usize,
    id: u32,
}

/// The modulatable controls: their text key (and n-th line) with the Studio parameter.
fn route_keys() -> &'static Vec<KeyTie> {
    static K: std::sync::OnceLock<Vec<KeyTie>> = std::sync::OnceLock::new();
    K.get_or_init(|| ties(Kind::Alchemy).iter().filter_map(|t| match t.loc {
        Loc::Nth(key, n, true) => Some(KeyTie { key, n: n as usize, id: t.id }),
        _ => None,
    }).collect())
}

/// A modulated line: where its blocks are and what they hold.
struct ModLine {
    start: usize,
    head_end: usize,
    blocks_end: usize,
    blocks: Vec<Blk>,
}

fn mod_line(s: &[u8], k: &KeyTie) -> Option<ModLine> {
    let start = *key_lines(s, k.key).get(k.n)?;
    let head = line_text(s, start);
    let head_end = eol(s, start);
    let n = nums(&head);
    let count: usize = if n.len() >= 3 { n[2].parse().ok()? } else { 0 };
    let mut blocks = Vec::new();
    let mut at = head_end;
    for _ in 0..count {
        let mut raw = String::new();
        let mut v = [0.0f64; 4];
        let mut e = at;
        for (j, label) in ["Type", "Id", "ModMap", "Depth"].iter().enumerate() {
            let l = line_text(s, e);
            let x = l.trim_start();
            let rest = x.strip_prefix(*label)?.trim_start().strip_prefix('=')?;
            v[j] = rest.trim().parse().ok()?;
            e = eol(s, e);
        }
        raw.push_str(&String::from_utf8_lossy(&s[at..e]));
        blocks.push(Blk { ty: v[0] as u32, id: v[1] as u32, mm: v[2] as u32, depth: v[3], raw });
        at = e;
    }
    Some(ModLine { start, head_end, blocks_end: at, blocks })
}

type Route = (u32, u32, usize, f32, u32);

/// The route pool as Studio holds it: (target, kind, index, depth, ModMap), in slot order.
fn routes(get: &dyn Fn(u32) -> f32) -> Vec<Route> {
    (0..am::ROUTES)
        .filter_map(|r| {
            let target = get(am::route(r, am::RT_TARGET)).round() as u32;
            let (kind, idx) = am::decode(get(am::route(r, am::RT_SRC)));
            (target != 0 && kind != 0 && get(am::route(r, am::RT_ON)) >= 0.5).then(|| (target, kind, idx, get(am::route(r, am::RT_DEPTH)), get(am::route(r, am::RT_MMAP)).round() as u32))
        })
        .collect()
}

fn depth_text(d: f32) -> String {
    format!("{:.4}", d as f64 / 2.0 + 0.5)
}

// ---- ids and snapshot ---------------------------------------------------------------------------------

fn all_ids() -> &'static Vec<u32> {
    static I: std::sync::OnceLock<Vec<u32>> = std::sync::OnceLock::new();
    I.get_or_init(|| {
        let mut v: Vec<u32> = FILTERS.iter().map(|f| f.0).collect();
        for r in 0..am::ROUTES {
            v.extend([am::RT_TARGET, am::RT_SRC, am::RT_ON, am::RT_DEPTH, am::RT_MMAP].map(|f| am::route(r, f)));
        }
        for i in 0..am::N {
            v.push(am::mseg(i, am::MS_EXISTS));
            v.push(am::mseg(i, am::MS_N));
            for k in 0..am::MSEG_PTS as u32 {
                v.extend((0..3).map(|j| am::mseg(i, am::MS_PT + 3 * k + j)));
            }
        }
        for p in 0..PATTERNS {
            v.push(arp::pat(p, 0));
            for (_, seq) in SEQ_KEYS {
                v.extend((0..STEPS).map(|k| arp::step(p, seq, k)));
            }
        }
        for r in 0..fx::RACKS {
            for sl in 0..fx::SLOTS {
                v.extend((0..2 + fx::KNOBS as u32).map(|f| fx::id(r, sl, f)));
            }
        }
        v
    })
}

pub fn snapshot(get: &dyn Fn(u32) -> f32) -> Vec<u32> {
    all_ids().iter().map(|&i| get(i).to_bits()).collect()
}

fn snap_get(seen: &[u32]) -> impl Fn(u32) -> f32 {
    let m: HashMap<u32, u32> = all_ids().iter().copied().zip(seen.iter().copied()).collect();
    move |id| m.get(&id).map_or(0.0, |&b| f32::from_bits(b))
}

// ---- seq lanes -----------------------------------------------------------------------------------------

fn seq_in(seq: usize, v: f32) -> f32 {
    match seq {
        arp::S_TUNE => (v - 0.5) * 48.0,
        arp::S_PAN => (v - 0.5) * 2.0,
        arp::S_SWING => v - 0.5,
        _ => v,
    }
}

fn seq_out(seq: usize, v: f32) -> f32 {
    match seq {
        arp::S_TUNE => v / 48.0 + 0.5,
        arp::S_PAN => v / 2.0 + 0.5,
        arp::S_SWING => v + 0.5,
        _ => v,
    }
}

/// The 9 lanes of pattern p's block: (label text, values).
fn arp_block(s: &[u8], p: usize) -> Option<(usize, usize, Vec<(String, Vec<f32>)>)> {
    let at = *key_lines(s, "arpNumSteps").get(p)?;
    let def = eol(s, at);
    if !line_text(s, def).starts_with("ArpDefault = 0") {
        return None;
    }
    let mut e = eol(s, def);
    let (b0, mut lanes) = (e, Vec::new());
    for label in ["Tie", "Length", "Swing", "Amp", "Tune", "Pan", "ArpMod1", "ArpMod2", "StrmRat"] {
        let l = line_text(s, e);
        let (name, rest) = l.split_once('=')?;
        if name.trim() != label {
            return None;
        }
        lanes.push((label.to_string(), rest.split_whitespace().filter_map(|x| x.parse().ok()).collect()));
        e = eol(s, e);
    }
    Some((b0, e, lanes))
}

fn lane_text(label: &str, vals: &[f32], tie: bool) -> String {
    let mut t = if label.len() >= 7 { format!("{label}=") } else { format!("{label} =") };
    while t.len() < 8 {
        t.push(' ');
    }
    for v in vals {
        if tie {
            t.push_str(&format!("{:<6}", v.round() as i32));
        } else {
            t.push_str(&format!("{:.3} ", v));
        }
    }
    t
}

// ---- load --------------------------------------------------------------------------------------------------

pub fn load(s: &[u8], set: &mut dyn FnMut(u32, f32)) {
    for (id, key) in FILTERS {
        if let Some(l) = crate::logic_state::text_nth(s, key, 0, false) {
            if let Some(st) = filter_to_studio(l.round() as u32) {
                set(id, st as f32);
            }
        }
    }
    // routes
    let mut r = 0;
    for k in route_keys() {
        let Some(m) = mod_line(s, k) else { continue };
        for b in &m.blocks {
            let Some((kind, idx)) = src_of(b.ty, b.id) else { continue };
            if builtin(k.id, kind, idx) || r >= am::ROUTES {
                continue;
            }
            set(am::route(r, am::RT_TARGET), k.id as f32);
            set(am::route(r, am::RT_SRC), am::code(kind, idx));
            set(am::route(r, am::RT_ON), 1.0);
            set(am::route(r, am::RT_DEPTH), ((b.depth - 0.5) * 2.0) as f32);
            set(am::route(r, am::RT_MMAP), b.mm as f32);
            r += 1;
        }
    }
    // MSEG
    for (i, at) in key_lines(s, "MsegEnv").into_iter().take(am::N).enumerate() {
        let h = line_text(s, at);
        let Some(n) = nums(&h).first().and_then(|x| x.parse::<usize>().ok()).filter(|&n| (2..=am::MSEG_PTS).contains(&n)) else { continue };
        let rows: Vec<Vec<f32>> = (0..3).map(|j| {
            let mut e = eol(s, at);
            for _ in 0..j {
                e = eol(s, e);
            }
            line_text(s, e).split_whitespace().filter_map(|x| x.parse().ok()).collect()
        }).collect();
        if rows.iter().any(|r| r.len() < n) {
            continue;
        }
        set(am::mseg(i, am::MS_EXISTS), 1.0);
        set(am::mseg(i, am::MS_N), n as f32);
        for k in 0..n {
            let b = am::MS_PT + 3 * k as u32;
            set(am::mseg(i, b), rows[0][k]);
            set(am::mseg(i, b + 1), rows[1][k]);
            set(am::mseg(i, b + 2), (rows[2][k] - 0.5) * 2.0);
        }
    }
    // arp patterns
    for p in 0..PATTERNS {
        let Some((_, _, lanes)) = arp_block(s, p) else { continue };
        let at = key_lines(s, "arpNumSteps")[p];
        if let Some(n) = nums(&line_text(s, at)).first().and_then(|x| x.parse::<f32>().ok()) {
            set(arp::pat(p, 0), n);
        }
        for (label, vals) in &lanes {
            if let Some(&(_, seq)) = SEQ_KEYS.iter().find(|x| x.0 == label) {
                for (k, &v) in vals.iter().take(STEPS).enumerate() {
                    set(arp::step(p, seq, k), seq_in(seq, v));
                }
            }
        }
    }
    // effects
    for (rack, slot, ty, params) in fx_blocks(s).into_iter().map(|b| (b.rack, b.slot, b.ty, b.params)) {
        let Some(t) = by_logic(ty) else { continue };
        if rack >= fx::RACKS || slot >= fx::SLOTS {
            continue;
        }
        set(fx::id(rack, slot, 0), t.studio as f32);
        set(fx::id(rack, slot, 1), 1.0);
        // (Studio keeps a knob as its 0..1 position, as Logic's text does)
        for (name, v) in params {
            let Some(p) = t.params.iter().find(|p| p.key == name && p.kind > 0) else { continue };
            set(fx::id(rack, slot, 2 + p.knob as u32), knob_in(p, v));
        }
    }
}

// ---- effect slots: Logic's parameter lines <-> Studio's knobs (logic_fx_map) -----------------------------

fn by_logic(ty: u32) -> Option<&'static T> {
    TABLE.iter().find(|t| t.logic == ty)
}

fn by_studio(ty: u32) -> Option<&'static T> {
    TABLE.iter().find(|t| t.studio == ty)
}

/// A Logic parameter value as the Studio knob position (filter menus: Logic's index -> Studio's type -> its menu position).
fn knob_in(p: &P, v: f32) -> f32 {
    match p.kind {
        3 => filter_to_studio(v.round() as u32).map_or(0.0, |s| s as f32 / (af::FILTER_TYPES.len() - 1) as f32),
        _ => v,
    }
}

/// The Studio knob position as Logic's text, in the number of decimals the line already has.
fn knob_out(p: &P, v: f32, like: &str) -> String {
    match p.kind {
        3 => filter_to_logic((v * (af::FILTER_TYPES.len() - 1) as f32).round() as u32).unwrap_or(0).to_string(),
        k => {
            let d = like.split_once('.').map_or(4, |x| x.1.len());
            let v = if k == 2 { (v >= 0.5) as u8 as f32 } else { v };
            format!("{v:.d$}")
        }
    }
}

struct FxBlock {
    rack: usize,
    slot: usize,
    ty: u32,
    start: usize,
    end: usize,
    params: Vec<(String, f32)>,
}

fn fx_blocks(s: &[u8]) -> Vec<FxBlock> {
    let mut v = Vec::new();
    let Some(ne) = key_lines(s, "NumEffects").first().copied() else { return v };
    let mut at = eol(s, ne);
    while line_text(s, at).starts_with("EffectRack = ") {
        let start = at;
        let get = |at: usize| nums(&line_text(s, at)).first().and_then(|x| x.parse::<f32>().ok());
        let rack = get(at).unwrap_or(0.0) as usize;
        let slot = get(eol(s, at)).unwrap_or(0.0) as usize;
        let ty = get(eol(s, eol(s, at))).unwrap_or(0.0) as u32;
        let mut e = at;
        for _ in 0..4 {
            e = eol(s, e);
        }
        let a = get(e).unwrap_or(0.0) as usize;
        e = eol(s, e);
        let b = get(e).unwrap_or(0.0) as usize;
        e = eol(s, e);
        let mut params = Vec::new();
        for _ in 0..a + b {
            let l = line_text(s, e);
            if let Some((n, x)) = l.split_once('=') {
                params.push((n.trim().to_string(), x.trim().parse().unwrap_or(0.0)));
            }
            e = eol(s, e);
        }
        v.push(FxBlock { rack, slot, ty, start, end: e, params });
        at = e;
    }
    v
}

// ---- save --------------------------------------------------------------------------------------------------

fn set_number(s: &mut Vec<u8>, line: usize, text: &str) {
    let l = &s[line..eol(s, line)];
    let eq = l.iter().position(|&c| c == b'=').unwrap() + 1;
    let a = line + eq + l[eq..].iter().take_while(|&&c| c == b' ').count();
    let b = a + s[a..].iter().take_while(|&&c| c != b' ' && c != b'\r' && c != b'\n').count();
    splice(s, a, b, text.as_bytes());
}

/// A whole effect block for Studio's slot: Logic's defaults, the mapped lines holding Studio's knobs.
fn block_text(rack: usize, slot: usize, t: &T, get: &dyn Fn(u32) -> f32, nl: &str) -> String {
    let mut out = format!("EffectRack = {rack}{nl}EffectSlot = {slot}{nl}EffectType = {}{nl}ExtraData = n/a{nl}AutomatableParams = {}{nl}NonAutomatableParams = {}{nl}", t.logic, t.auto, t.non);
    for p in t.params {
        let v = if p.kind > 0 { knob_out(p, get(fx::id(rack, slot, 2 + p.knob as u32)), p.def) } else { p.def.to_string() };
        out.push_str(&format!("{} = {v}{nl}", p.key));
    }
    out
}

pub fn save(state: &[u8], seen: &[u32], get: &dyn Fn(u32) -> f32) -> Vec<u8> {
    let mut s = state.to_vec();
    let before = snap_get(seen);
    let changed = |mut ids: Box<dyn Iterator<Item = u32>>| ids.any(|i| get(i).to_bits() != before(i).to_bits());
    let mut edited = false;
    // filter types
    for (id, key) in FILTERS {
        if get(id).to_bits() != before(id).to_bits() {
            if let Some(l) = filter_to_logic(get(id).round() as u32) {
                if let Some(&at) = key_lines(&s, key).first() {
                    set_number(&mut s, at, &l.to_string());
                    edited = true;
                }
            }
        }
    }
    // routes
    let (r_now, r_then) = (routes(get), routes(&before));
    for k in route_keys() {
        let now: Vec<&Route> = r_now.iter().filter(|r| r.0 == k.id).collect();
        let then: Vec<&Route> = r_then.iter().filter(|r| r.0 == k.id).collect();
        if now.len() == then.len() && now.iter().zip(&then).all(|(a, b)| a.1 == b.1 && a.2 == b.2 && a.3.to_bits() == b.3.to_bits() && a.4 == b.4) {
            continue;
        }
        let Some(m) = mod_line(&s, k) else { continue };
        let mut pool: Vec<Option<&Route>> = now.iter().map(|r| Some(*r)).collect();
        let mut out = String::new();
        let mut count = 0;
        for b in &m.blocks {
            match src_of(b.ty, b.id).filter(|&(kd, i)| !builtin(k.id, kd, i)) {
                None => {
                    out.push_str(&b.raw);
                    count += 1;
                }
                Some((kd, i)) => {
                    let Some(slot) = pool.iter_mut().find(|r| r.is_some_and(|r| r.1 == kd && r.2 == i && r.4 == b.mm)) else { continue };
                    let r = slot.take().unwrap();
                    let was = then.iter().find(|t| t.1 == kd && t.2 == i && t.4 == b.mm);
                    if was.is_some_and(|w| w.3.to_bits() == r.3.to_bits()) {
                        out.push_str(&b.raw);
                    } else {
                        let nl = if b.raw.contains("\r\n") { "\r\n" } else { "\n" };
                        out.push_str(&format!("  Type = {}{nl}  Id = {}{nl}  ModMap = {}{nl}  Depth = {}{nl}", b.ty, b.id, b.mm, depth_text(r.3)));
                    }
                    count += 1;
                }
            }
        }
        for r in pool.into_iter().flatten() {
            let Some((ty, id)) = type_of(r.1, r.2) else { continue };
            out.push_str(&format!("  Type = {ty}\r\n  Id = {id}\r\n  ModMap = {}\r\n  Depth = {}\r\n", r.4, depth_text(r.3)));
            count += 1;
        }
        splice(&mut s, m.head_end, m.blocks_end, out.as_bytes());
        // the head line: value, depth, count
        let head = line_text(&s, m.start);
        let n = nums(&head);
        let first = n.first().copied().unwrap_or("0").to_string();
        let mid = n.get(1).copied().unwrap_or("0.0000").to_string();
        let new = if count == 0 { format!("{} = {first}", k.key) } else { format!("{} = {first} {mid} {count}", k.key) };
        let e = eol(&s, m.start);
        let tail = if s[..e].ends_with(b"\r\n") { "\r\n" } else { "\n" };
        splice(&mut s, m.start, e, format!("{new}{tail}").as_bytes());
        edited = true;
    }
    // MSEG
    for i in 0..am::N {
        let ids = [am::mseg(i, am::MS_EXISTS), am::mseg(i, am::MS_N)].into_iter().chain((0..am::MSEG_PTS as u32 * 3).map(move |j| am::mseg(i, am::MS_PT + j)));
        if !changed(Box::new(ids)) {
            continue;
        }
        let Some(&at) = key_lines(&s, "MsegEnv").get(i) else { continue };
        let n = (get(am::mseg(i, am::MS_N)).round() as usize).clamp(2, am::MSEG_PTS);
        let h = line_text(&s, at);
        let m = nums(&h).get(1).copied().unwrap_or("2").to_string();
        let mut t = format!("MsegEnv = {n} {m}\r\n");
        for j in 0..3u32 {
            for k in 0..n as u32 {
                let v = get(am::mseg(i, am::MS_PT + 3 * k + j));
                t.push_str(&format!("{:.8}\t", if j == 2 { v / 2.0 + 0.5 } else { v }));
            }
            t.push_str("\r\n");
        }
        let mut e = at;
        for _ in 0..4 {
            e = eol(&s, e);
        }
        splice(&mut s, at, e, t.as_bytes());
        edited = true;
    }
    // arp patterns
    for p in 0..PATTERNS {
        let ids = std::iter::once(arp::pat(p, 0)).chain(SEQ_KEYS.iter().flat_map(move |&(_, q)| (0..STEPS).map(move |k| arp::step(p, q, k))));
        if !changed(Box::new(ids)) {
            continue;
        }
        let Some(&at) = key_lines(&s, "arpNumSteps").get(p) else { continue };
        let n = (get(arp::pat(p, 0)).round() as usize).clamp(1, STEPS);
        let mut lanes: Vec<(String, Vec<f32>)> = Vec::new();
        let old = arp_block(&s, p);
        for label in ["Tie", "Length", "Swing", "Amp", "Tune", "Pan", "ArpMod1", "ArpMod2", "StrmRat"] {
            let v = match SEQ_KEYS.iter().find(|x| x.0 == label) {
                Some(&(_, seq)) => (0..n).map(|k| seq_out(seq, get(arp::step(p, seq, k)))).collect(),
                None => old.as_ref().and_then(|o| o.2.iter().find(|l| l.0 == label)).map_or(vec![0.0; n], |l| (0..n).map(|k| l.1.get(k).copied().unwrap_or(0.0)).collect()),
            };
            lanes.push((label.to_string(), v));
        }
        let mut t = String::new();
        for (label, v) in &lanes {
            t.push_str(&lane_text(label, v, label == "Tie"));
            t.push_str("\r\n");
        }
        match old {
            Some((b0, b1, _)) => splice(&mut s, b0, b1, t.as_bytes()),
            None => {
                let def = eol(&s, at);
                let d2 = eol(&s, def);
                splice(&mut s, def, d2, format!("ArpDefault = 0\r\n{t}").as_bytes());
            }
        }
        set_number(&mut s, at, &n.to_string());
        edited = true;
    }
    // effects
    let mut want: Vec<(usize, usize)> = Vec::new();
    for rack in 0..fx::RACKS {
        for slot in 0..fx::SLOTS {
            let ids = (0..2 + fx::KNOBS as u32).map(move |f| fx::id(rack, slot, f));
            if changed(Box::new(ids)) {
                want.push((rack, slot));
            }
        }
    }
    for (rack, slot) in want {
        let ty = get(fx::id(rack, slot, 0)).round() as u32;
        let on = get(fx::id(rack, slot, 1)) >= 0.5;
        let tbl = by_studio(ty);
        let logic_ty = tbl.map(|t| t.logic);
        let blocks = fx_blocks(&s);
        let at_block = blocks.iter().find(|b| b.rack == rack && b.slot == slot);
        let flag = key_lines(&s, &format!("Slt{}On", slot + 1)).get(rack).copied();
        let ne = key_lines(&s, "NumEffects").first().copied();
        match (at_block, logic_ty) {
            (Some(b), Some(lt)) if b.ty == lt && ty != 0 => {
                // patch the changed knobs in place (each line keeps its own number format)
                let t = tbl.unwrap();
                let mut e = b.start;
                for _ in 0..6 {
                    e = eol(&s, e);
                }
                while e < b.end {
                    let l = line_text(&s, e);
                    if let Some((name, x)) = l.split_once('=') {
                        if let Some(p) = t.params.iter().find(|p| p.key == name.trim() && p.kind > 0) {
                            let id = fx::id(rack, slot, 2 + p.knob as u32);
                            if get(id).to_bits() != before(id).to_bits() {
                                set_number(&mut s, e, &knob_out(p, get(id), x.trim()));
                            }
                        }
                    }
                    e = eol(&s, e);
                }
                if let Some(f) = flag {
                    set_number(&mut s, f, if on { "1" } else { "0" });
                }
                edited = true;
            }
            (Some(b), Some(lt)) if ty != 0 => {
                // another effect type in the slot: its whole block
                let nl = if s[b.start..b.end].windows(2).any(|w| w == b"\r\n") { "\r\n" } else { "\n" };
                let t = tbl.unwrap();
                let _ = lt;
                splice(&mut s, b.start, b.end, block_text(rack, slot, t, get, nl).as_bytes());
                if let Some(f) = flag {
                    set_number(&mut s, f, if on { "1" } else { "0" });
                }
                edited = true;
            }
            (Some(b), _) if ty == 0 => {
                splice(&mut s, b.start, b.end, b"");
                if let Some(f) = flag {
                    set_number(&mut s, f, "0");
                }
                if let Some(ne) = ne {
                    let n = nums(&line_text(&s, ne)).first().and_then(|x| x.parse::<i32>().ok()).unwrap_or(1);
                    set_number(&mut s, ne, &(n - 1).max(0).to_string());
                }
                edited = true;
            }
            (None, Some(_)) if ty != 0 => {
                let t = tbl.unwrap();
                let tx = block_text(rack, slot, t, get, "\r\n");
                let (Some(ne), Some(_)) = (ne, flag) else { continue };
                // after the last block that sorts before this one
                let mut at = eol(&s, ne);
                for b in fx_blocks(&s) {
                    if (b.rack, b.slot) < (rack, slot) {
                        at = b.end;
                    }
                }
                splice(&mut s, at, at, tx.as_bytes());
                let ne = key_lines(&s, "NumEffects")[0];
                let n = nums(&line_text(&s, ne)).first().and_then(|x| x.parse::<i32>().ok()).unwrap_or(0);
                set_number(&mut s, ne, &(n + 1).to_string());
                let f = key_lines(&s, &format!("Slt{}On", slot + 1))[rack];
                set_number(&mut s, f, if on { "1" } else { "0" });
                edited = true;
            }
            _ => {}
        }
    }
    if edited {
        fix_lengths(&mut s);
    }
    s
}
