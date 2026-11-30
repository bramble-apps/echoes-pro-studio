//! The Chord track (global tracks) as Logic 13 saves it: N4x -> N69 (C at bar 1, Logic's default
//! chord) and N69b (F#m7/A at bar 2 for two bars, G at bar 4 for one), read also from the E-files'
//! Session Player chords (several chords in one region).
//!
//! - The "Global Harmonies" folder (MSeq / Trak / EvSq 0x100000, the MSeq named so) places chord
//!   regions: a 5-unit 0x20 record each, as a track's region placement: pos = 34560 + the region's
//!   start tick (N4x's own region placement: 38400 for its start 3840), unit 2 u32 @0 the region's
//!   sequence >> 16. The folder's MSeq @0xC1 = 0x54 (E12 too), @0xF2 = the first chord region's
//!   sequence >> 16 and @0x106 = 1, its Trak @0x26 = 0x14, once it holds chords (N69, N69b).
//! - A chord region: a "MIDI Region" sequence (Logic's N69 MSeq, its length @0x7E and start @0x122
//!   as morewrites::set_region_span writes them, u32 @0xEE its own id >> 16) whose EvSq holds a
//!   2-unit 0x32 record (07 @12) and one 2-unit 0x70 chord record per chord (pos 38400 + the tick
//!   in the region, byte 12 = 0x67). Each chord Logic's Chord track makes gets its own region
//!   (N69b, even for adjacent chords); a chord ends at the next one or at its region's end.
//! - The chord record's second unit (the spelling and scale: see `accidental`, `scale_for`): u16 @0 the chord's intervals above its root (bit n = n
//!   semitones: 0x091 major, 0x089 minor, 0x489 m7), @2 07 for every triad without a bass in the
//!   samples, 02 for F#m7/A (whether it follows the bass or the seventh isn't known: 02 is written
//!   when a chord has a bass: N69c's Ab/C has it too), @3 the bass's pitch class (0x0F: none),
//!   @4 the root's accidental (1 flat, 2 natural, 3 sharp: N69c, N69b, N69; the bass is spelled
//!   with it: the Mac's W69 got A#maj7/Cx from a 3 here),
//!   @5 the root's pitch class; @12 0x80, @13 the root's accidental << 4 | its pitch class (the
//!   Mac's W69: without it Logic spelled Bb A#), @14 u16 the chord's scale as a mask above the
//!   root (C major 0x0AB5); the E-files' Session Player chords have 00 7F 00 00 there.
//! - Song: one record for each new sequence (type 23) in both UUID tables.
//!
//! Written: a first set of chords (one region per chord, as N69b); in a project that has some,
//! the old chords paired with the new (same chord, same position, else in order) and each change
//! made on the records above: a renamed chord's second unit rewritten; a chord alone in its region
//! (Logic's Chord track's own) moved / resized with its region (placement pos, MSeq span); a
//! chord in a region of several (the E-files') moved inside it or, the last one, resized with
//! the region's end; a deleted chord's placement taken out of the folder (its region alone; its
//! MSeq / Trak / EvSq stay, unreferenced, as Logic leaves deleted regions until it tidies up:
//! UNTESTED, no sample deletes a chord) or its two units out of a region of several; new chords
//! as new regions. Folder placements are kept in time order.
//! Not written: the u32 9 bytes before the region MSeq's end (as newglobal.rs), the selection.

use crate::chunks::Chunk;
use crate::writeback::{current, not_undo, Edits};
use crate::Project;

const TEMPLATE: &[u8] = include_bytes!("../assets/globals/chord-region.bin");
const FOLDER: u32 = 0x10_0000;
const PLACE_ONE: u32 = 34560;
const NAMES: [&str; 12] = ["C", "C#", "D", "Eb", "E", "F", "F#", "G", "Ab", "A", "Bb", "B"];
/// Chord qualities Studio writes: (suffix, intervals above the root).
const QUALITIES: &[(&str, u16)] = &[("", 0x091), ("m", 0x089), ("dim", 0x049), ("aug", 0x111), ("sus4", 0x0A1), ("sus2", 0x085), ("7", 0x491), ("maj7", 0x891), ("m7", 0x489), ("m7b5", 0x449), ("dim7", 0x249), ("6", 0x291), ("m6", 0x289)];

fn rd32(b: &[u8], o: usize) -> u32 {
    u32::from_le_bytes(b[o..o + 4].try_into().unwrap())
}

fn pitch_class(s: &str) -> Option<(u8, usize)> {
    let mut c = s.chars();
    let base: i32 = match c.next()? {
        'C' => 0,
        'D' => 2,
        'E' => 4,
        'F' => 5,
        'G' => 7,
        'A' => 9,
        'B' => 11,
        _ => return None,
    };
    match c.next() {
        Some(x @ ('#' | '♯')) => Some((((base + 1) % 12) as u8, 1 + x.len_utf8())),
        Some(x @ ('b' | '♭')) => Some((((base + 11) % 12) as u8, 1 + x.len_utf8())),
        _ => Some((base as u8, 1)),
    }
}

/// A chord name ("F#m7/A") as (root, intervals, bass); None: not a quality Studio writes.
pub fn parse(name: &str) -> Option<(u8, u16, Option<u8>)> {
    let (main, bass) = match name.split_once('/') {
        Some((m, b)) => (m, Some(b)),
        None => (name, None),
    };
    let (root, n) = pitch_class(main)?;
    let mask = QUALITIES.iter().find(|q| q.0 == &main[n..])?.1;
    let bass = match bass {
        Some(b) => {
            let (pc, k) = pitch_class(b)?;
            if k != b.len() {
                return None;
            }
            Some(pc)
        }
        None => None,
    };
    Some((root, mask, bass))
}

/// The name of a chord record's second unit.
fn name_of(u: &[u8]) -> String {
    let mask = u16::from_le_bytes([u[0], u[1]]);
    let root = spelled(u[5] % 12, Some(u[4]));
    let q = QUALITIES.iter().find(|q| q.1 == mask).map(|q| q.0.to_string()).unwrap_or_else(|| format!("({mask:03x})"));
    // (the bass in the root's accidentals: Logic spelled W69's D under an A# root Cx)
    match u[3] {
        b if b < 12 => format!("{root}{q}/{}", spelled(b, Some(u[4]))),
        _ => format!("{root}{q}"),
    }
}

/// The root's accidental as Logic codes it (unit byte 4 and the high nibble of byte 13: C 0x20,
/// G 0x27, F# 0x36, Bb 0x1A, Eb 0x13, Ab 0x18 in N69 / N69b / N69c): 1 flat, 2 natural, 3 sharp.
pub fn accidental(name: &str) -> u8 {
    match name.chars().nth(1) {
        Some('#' | '♯') => 3,
        Some('b' | '♭') => 1,
        _ => 2,
    }
}

/// The chord's scale: the major key nearest to the project's key (`key`, its tonic's pitch
/// class) on the circle of fifths that holds every chord tone (the flat side first for a flat
/// root, else the sharp side), as a mode on the chord's root (bit n = n semitones above it).
/// Fits N69 / N69b: C Ionian, G Mixolydian in C; F#m7 Phrygian (D major).
pub fn scale_for(root: u8, mask: u16, key: u8, acc: u8) -> u16 {
    let tones: Vec<u8> = (0..12).filter(|i| mask & (1 << i) != 0).map(|i| (root + i) % 12).collect();
    let major = |k: u8| [0u8, 2, 4, 5, 7, 9, 11].map(|i| (k + i) % 12);
    let mut keys = vec![key % 12];
    for d in 1..=6u8 {
        let (flat, sharp) = ((key + 5 * d) % 12, (key + 7 * d) % 12);
        if acc == 1 { keys.extend([flat, sharp]) } else { keys.extend([sharp, flat]) }
    }
    let k = keys.into_iter().find(|&k| tones.iter().all(|t| major(k).contains(t))).unwrap_or(root);
    major(k).iter().fold(0u16, |m, pc| m | 1 << ((pc + 12 - root) % 12))
}

fn chord_unit(root: u8, mask: u16, bass: Option<u8>, acc: u8, key: u8) -> [u8; 16] {
    let mut u = [0u8; 16];
    u[0..2].copy_from_slice(&mask.to_le_bytes());
    u[2] = if bass.is_some() { 2 } else { 7 };
    u[3] = bass.unwrap_or(0x0F);
    u[4] = acc;
    u[5] = root;
    u[7] = 0xB2;
    u[12] = 0x80;
    u[13] = acc << 4 | root;
    u[14..16].copy_from_slice(&scale_for(root, mask, key, acc).to_le_bytes());
    u
}

/// A pitch class's name with accidental code `acc` (1 flat, 2 natural, 3 sharp; None: Studio's
/// default names).
fn spelled(pc: u8, acc: Option<u8>) -> String {
    const SHARP: [&str; 12] = ["C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B"];
    const FLAT: [&str; 12] = ["C", "Db", "D", "Eb", "E", "F", "Gb", "G", "Ab", "A", "Bb", "B"];
    match acc {
        Some(1) => FLAT[pc as usize].into(),
        Some(3) => SHARP[pc as usize].into(),
        _ => NAMES[pc as usize].into(),
    }
}

fn units(pl: &[u8]) -> Vec<&[u8]> {
    pl.chunks_exact(16).collect()
}

/// A chord region as the file has it: its placement in the folder (first unit, unit count), its
/// sequence, start and length, its EvSq and MSeq (chunk indices), and its chords (the chord
/// record's first unit, the tick in the region, the name).
struct RegionAt {
    place: usize,
    seq: u32,
    start: u32,
    len: u32,
    ev: Option<usize>,
    ms: Option<usize>,
    chords: Vec<(usize, u32, String)>,
}

/// The Chord track's regions (indices into `cs`; the last copy of each chunk, undo left out),
/// and the folder's EvSq.
fn locate(cs: &[&Chunk]) -> Option<(usize, Vec<RegionAt>)> {
    let last = |tag: &str, id: u32| (0..cs.len()).rev().find(|&i| cs[i].is(tag) && cs[i].id == id && not_undo(cs[i]));
    let fi = last("EvSq", FOLDER)?;
    let us = units(cs[fi].payload);
    let mut out = Vec::new();
    let mut k = 0;
    while k < us.len() {
        let u = us[k];
        if u[0] == 0xF1 {
            break;
        }
        let n = 1 + us[k + 1..].iter().take_while(|x| x[7] & 0x80 != 0).count();
        if u[0] == 0x20 && n >= 3 {
            let seq = rd32(us[k + 2], 0) << 16;
            let ms = (0..cs.len()).rev().find(|&i| cs[i].is("MSeq") && cs[i].id == seq && cs[i].layout_known() && not_undo(cs[i]));
            let len = ms.and_then(|i| crate::morewrites::mseq_u32(cs[i].payload, 0x80)).unwrap_or(0);
            let ev = last("EvSq", seq);
            let mut chords = Vec::new();
            if let Some(ev) = ev {
                let r = units(cs[ev].payload);
                for j in 0..r.len().saturating_sub(1) {
                    if r[j][0] == 0x70 && r[j][12] == 0x67 && r[j + 1][7] & 0x80 != 0 {
                        chords.push((j, rd32(r[j], 4).saturating_sub(crate::events::EVENT_BAR_ONE), name_of(r[j + 1])));
                    }
                }
            }
            out.push(RegionAt { place: k, seq, start: rd32(u, 4).saturating_sub(PLACE_ONE), len, ev, ms, chords });
        }
        k += n;
    }
    Some((fi, out))
}

/// Each chord (tick, length, name) as read, with its region and its place in the region.
fn chords_of(regions: &[RegionAt]) -> Vec<((u32, u32, String), usize, usize)> {
    let mut out = Vec::new();
    for (ri, r) in regions.iter().enumerate() {
        for (ci, (_, t, name)) in r.chords.iter().enumerate() {
            let end = r.chords.get(ci + 1).map_or(r.len, |x| x.1);
            out.push(((r.start + t, end.saturating_sub(*t), name.clone()), ri, ci));
        }
    }
    out.sort_by_key(|c| c.0 .0);
    out
}

/// The Chord track's chords (tick, length, name) into `p.global.chords`.
pub(crate) fn read(live: &[&Chunk], p: &mut Project) {
    let Some((_, regions)) = locate(live) else { return };
    p.global.chords = chords_of(&regions).into_iter().map(|c| c.0).collect();
}

/// The project key's tonic as the chord scales take it (a minor key: its relative major's).
fn key_of(p: &Project) -> u8 {
    crate::timeline::root_of(&p.key).map_or(0, |r| (r.rem_euclid(12) as u8 + if p.key.to_lowercase().contains("minor") { 3 } else { 0 }) % 12)
}

/// Old chords paired with new ones: the same chord, else the same position (an edit), else the
/// rest in order when as many are left (moves); (old, new) indices, then the old ones deleted
/// and the new ones added.
fn pair(was: &[(u32, u32, String)], now: &[(u32, u32, String)]) -> (Vec<(usize, usize)>, Vec<usize>, Vec<usize>) {
    let mut pairs = Vec::new();
    let (mut ow, mut nw): (Vec<bool>, Vec<bool>) = (vec![false; was.len()], vec![false; now.len()]);
    for same in [true, false] {
        for (i, o) in was.iter().enumerate() {
            if ow[i] {
                continue;
            }
            if let Some(j) = (0..now.len()).find(|&j| !nw[j] && now[j].0 == o.0 && (!same || now[j] == *o)) {
                pairs.push((i, j));
                ow[i] = true;
                nw[j] = true;
            }
        }
    }
    let (ol, nl): (Vec<usize>, Vec<usize>) = ((0..was.len()).filter(|&i| !ow[i]).collect(), (0..now.len()).filter(|&j| !nw[j]).collect());
    if ol.len() == nl.len() {
        pairs.extend(ol.into_iter().zip(nl));
        return (pairs, Vec::new(), Vec::new());
    }
    (pairs, ol, nl)
}

/// Writes the Chord track's changes (see the module notes).
pub(crate) fn pass(p: &Project, before: &Project, chunks: &[Chunk], e: &mut Edits, left: &mut Vec<String>) {
    if p.global.chords == before.global.chords {
        return;
    }
    let refs: Vec<&Chunk> = chunks.iter().collect();
    let Some((fi, regions)) = locate(&refs) else {
        left.push("chords (the Global Harmonies folder isn't known)".into());
        return;
    };
    let key = key_of(p);
    let was = chords_of(&regions);
    let was_list: Vec<(u32, u32, String)> = was.iter().map(|c| c.0.clone()).collect();
    let (pairs, gone, added) = pair(&was_list, &p.global.chords);
    // region edits: (region) -> new start / length; chord record edits by (region, chord)
    let mut span: std::collections::HashMap<usize, (u32, u32)> = Default::default();
    let mut ev_units: std::collections::HashMap<usize, Vec<[u8; 16]>> = Default::default();
    let mut drop_region: std::collections::HashSet<usize> = Default::default();
    let mut drop_chord: std::collections::HashSet<(usize, usize)> = Default::default();
    let mut bad = Vec::new();
    let ev_of = |ev_units: &mut std::collections::HashMap<usize, Vec<[u8; 16]>>, r: &RegionAt| -> Option<usize> {
        let ev = r.ev?;
        ev_units.entry(ev).or_insert_with(|| units(current(e, chunks, ev)).iter().map(|u| <[u8; 16]>::try_from(*u).unwrap()).collect());
        Some(ev)
    };
    for &(i, j) in &pairs {
        let (o, ri, ci) = (&was[i].0, was[i].1, was[i].2);
        let n = &p.global.chords[j];
        if o == n {
            continue;
        }
        let r = &regions[ri];
        let Some(ev) = ev_of(&mut ev_units, r) else {
            bad.push(n.2.clone());
            continue;
        };
        let unit = r.chords[ci].0;
        if o.2 != n.2 {
            match parse(&n.2) {
                Some((root, mask, bass)) => ev_units.get_mut(&ev).unwrap()[unit + 1] = chord_unit(root, mask, bass, accidental(&n.2), key),
                None => {
                    bad.push(n.2.clone());
                    continue;
                }
            }
        }
        if (o.0, o.1) == (n.0, n.1) {
            continue;
        }
        if r.chords.len() == 1 {
            // (one chord per region, as Logic's Chord track makes them: the region moves and
            // resizes, its chord stays at its start)
            span.insert(ri, (n.0.saturating_sub(r.chords[0].1), n.1.max(1) + r.chords[0].1));
            continue;
        }
        // (a chord in a region of several: it moves inside the region, between its neighbours;
        // the last one's length is the region's end)
        // (neighbours as they are now: deleted ones skipped, moved ones where they go)
        let now_at = |c: usize| -> Option<u32> {
            let wi = was.iter().position(|w| w.1 == ri && w.2 == c)?;
            if gone.contains(&wi) {
                return None;
            }
            Some(pairs.iter().find(|x| x.0 == wi).map_or(r.start + r.chords[c].1, |x| p.global.chords[x.1].0))
        };
        let prev = (0..ci).rev().find_map(now_at).map_or(r.start, |t| t + 1);
        let next_c = (ci + 1..r.chords.len()).find_map(now_at);
        let next = next_c.unwrap_or(r.start + r.len);
        let last = next_c.is_none();
        if n.0 < prev || n.0 >= next || !last && n.0 + n.1 != next {
            bad.push(n.2.clone());
            continue;
        }
        let pos = (crate::events::EVENT_BAR_ONE + n.0 - r.start).to_le_bytes();
        ev_units.get_mut(&ev).unwrap()[unit][4..8].copy_from_slice(&pos);
        if last {
            span.insert(ri, (r.start, n.0 + n.1 - r.start));
        }
    }
    for &i in &gone {
        let (ri, ci) = (was[i].1, was[i].2);
        let r = &regions[ri];
        let left_here = r.chords.len() - drop_chord.iter().filter(|x| x.0 == ri).count();
        if left_here <= 1 {
            drop_region.insert(ri);
        } else {
            drop_chord.insert((ri, ci));
        }
    }
    for (ri, r) in regions.iter().enumerate() {
        let mine: Vec<usize> = drop_chord.iter().filter(|x| x.0 == ri).map(|x| x.1).collect();
        if mine.is_empty() || drop_region.contains(&ri) {
            continue;
        }
        let Some(ev) = ev_of(&mut ev_units, r) else { continue };
        let mut skip: Vec<usize> = mine.iter().flat_map(|&ci| [r.chords[ci].0, r.chords[ci].0 + 1]).collect();
        skip.sort_unstable();
        for u in skip.into_iter().rev() {
            ev_units.get_mut(&ev).unwrap().remove(u);
        }
        // (the region's first chord gone: the region still starts where it did)
    }
    for (ev, us) in ev_units {
        e.payload.insert(ev, us.concat());
    }
    for (&ri, &(start, len)) in &span {
        if let Some(mi) = regions[ri].ms {
            let mut m = current(e, chunks, mi).to_vec();
            crate::morewrites::set_region_span(&mut m, start, len);
            e.payload.insert(mi, m);
        }
    }
    // new chords: a region each (as N69b), written as `add` below
    let parsed: Option<Vec<(u32, u32, (u8, u16, Option<u8>), u8)>> = added.iter().map(|&j| p.global.chords.get(j)).map(|c| c.and_then(|(t, l, n)| Some((*t, *l, parse(n)?, accidental(n))))).collect();
    let Some(parsed) = parsed else {
        left.push("chords (a chord name Studio can't write)".into());
        return;
    };
    let (new_places, first, new_seqs) = if parsed.is_empty() { (Vec::new(), None, Vec::new()) } else {
        match add(chunks, e, &parsed, key) {
            Some(x) => x,
            None => {
                left.push("chords (no sequence to follow)".into());
                return;
            }
        }
    };
    // the folder: its placements (moved, removed, added), in time order before the end
    let pl = current(e, chunks, fi).to_vec();
    let us = units(&pl);
    let end = us.iter().position(|u| u[0] == 0xF1).unwrap_or(us.len());
    let mut recs: Vec<(u32, Vec<u8>)> = Vec::new();
    let mut k = 0;
    while k < end {
        let n = 1 + us[k + 1..end].iter().take_while(|x| x[7] & 0x80 != 0).count();
        let mut b: Vec<u8> = us[k..k + n].concat();
        let ri = regions.iter().position(|r| r.place == k);
        if ri.is_some_and(|ri| drop_region.contains(&ri)) {
            k += n;
            continue;
        }
        if let Some((start, _)) = ri.and_then(|ri| span.get(&ri)) {
            b[4..8].copy_from_slice(&(PLACE_ONE + start).to_le_bytes());
        }
        recs.push((rd32(&b, 4), b));
        k += n;
    }
    recs.extend(new_places.iter().cloned());
    recs.sort_by_key(|r| r.0);
    let mut out: Vec<u8> = recs.iter().flat_map(|r| r.1.iter().copied()).collect();
    out.extend_from_slice(&pl[end * 16..]);
    e.payload.insert(fi, out);
    // the folder's MSeq / Trak: once it holds chords (N69, N69b); @0xF2 the first chord region's
    // sequence: when that region is deleted, the earliest one left (UNTESTED: no sample deletes)
    if let Some(mi) = (0..fi).rev().find(|&i| chunks[i].is("MSeq") && chunks[i].id == FOLDER) {
        let mut m = current(e, chunks, mi).to_vec();
        if m.len() > 0x106 - 36 {
            let was = m[0xF2 - 36] as u32;
            let gone = regions.iter().enumerate().any(|(ri, r)| drop_region.contains(&ri) && r.seq >> 16 == was);
            let earliest = regions.iter().enumerate().filter(|(ri, _)| !drop_region.contains(ri)).map(|(ri, r)| (span.get(&ri).map_or(r.start, |x| x.0), r.seq)).chain(new_places.iter().zip(&new_seqs).map(|(pl, s)| (pl.0 - PLACE_ONE, *s))).min().map(|x| x.1);
            let f = if before.global.chords.is_empty() { first } else if gone { earliest } else { None };
            if before.global.chords.is_empty() {
                m[0xC1 - 36] = 0x54;
                m[0x106 - 36] = 1;
            }
            if let Some(f) = f {
                m[0xF2 - 36] = (f >> 16) as u8;
            }
            e.payload.insert(mi, m);
        }
    }
    if before.global.chords.is_empty() {
        if let Some(ti) = (0..fi).rev().find(|&i| chunks[i].is("Trak") && chunks[i].id == FOLDER && chunks[i].payload.len() > 2) {
            let mut t = current(e, chunks, ti).to_vec();
            if t.len() > 2 {
                t[0x26 - 36] = 0x14;
                e.payload.insert(ti, t);
            }
        }
    }
    if !bad.is_empty() {
        left.push(format!("chord changes ({})", bad.join(", ")));
    }
}

/// New chord regions (one per chord, as N69b): their chunks after the last sequence below them,
/// their Song records; the folder placements (position, bytes) and the first new sequence.
fn add(chunks: &[Chunk], e: &mut Edits, parsed: &[(u32, u32, (u8, u16, Option<u8>), u8)], key: u8) -> Option<(Vec<(u32, Vec<u8>)>, Option<u32>, Vec<u32>)> {
    let tpl = crate::newtrack::split(TEMPLATE).expect("the chord template walks");
    let used: std::collections::HashSet<u32> = chunks.iter().filter(|c| c.is("MSeq") || c.is("Trak") || c.is("EvSq")).map(|c| c.id & 0xFFFF_0000).collect();
    let mut free = (1..0x4000u32).map(|k| k << 18).filter(|i| !used.contains(i));
    let mut new_chunks = Vec::new();
    let mut places = Vec::new();
    let mut song = Vec::new();
    let mut first = None;
    for &(tick, len, (root, mask, bass), acc) in parsed {
        let Some(seq) = free.next() else { break };
        first.get_or_insert(seq);
        let mut ms = tpl[0].clone();
        ms[8..12].copy_from_slice(&seq.to_le_bytes());
        let mut pl = ms[36..].to_vec();
        crate::morewrites::set_region_span(&mut pl, tick, len.max(1));
        if let Some(o) = crate::morewrites::mseq_at(&pl, 0xF0) {
            pl[o..o + 4].copy_from_slice(&(seq >> 16).to_le_bytes());
        }
        ms.truncate(36);
        ms.extend(pl);
        let mut tr = tpl[1].clone();
        tr[8..12].copy_from_slice(&seq.to_le_bytes());
        let mut ev = tpl[2].clone();
        ev[8..12].copy_from_slice(&seq.to_le_bytes());
        // (the template's 0x32 record, the chord record, the end)
        let mut epl = ev[36..36 + 32].to_vec();
        let mut c = ev[36 + 32..36 + 48].to_vec();
        c[15] = 0x01;
        epl.extend(c);
        epl.extend(chord_unit(root, mask, bass, acc, key));
        epl.extend(crate::writeback::end_unit(&ev[36..]));
        ev.truncate(36);
        ev[28..36].copy_from_slice(&(epl.len() as u64).to_le_bytes());
        ev.extend(epl);
        new_chunks.extend([ms, tr, ev]);
        let mut place = vec![0u8; 80];
        place[0] = 0x20;
        place[4..8].copy_from_slice(&(PLACE_ONE + tick).to_le_bytes());
        place[13] = 0x04;
        place[16 + 4] = 1;
        place[16 + 7] = 0x89;
        place[16 + 12..16 + 16].copy_from_slice(&[0xFF, 0xFF, 0xFF, 0x3F]);
        place[32..36].copy_from_slice(&(seq >> 16).to_le_bytes());
        place[32 + 7] = 0x88;
        place[48 + 1] = 0x06;
        place[48 + 6] = 0x06;
        place[48 + 7] = 0x8A;
        place[64 + 7] = 0x88;
        places.push((PLACE_ONE + tick, place));
        song.push((23u32, seq >> 16));
    }
    // the regions after the last sequence below them (all ids above: after the last one)
    let below = first.unwrap_or(0);
    let at = (0..chunks.len()).rev().find(|&i| chunks[i].is("EvSq") && chunks[i].index == 23 && not_undo(&chunks[i]) && chunks[i].id < below)?;
    e.after.entry(at).or_default().extend(new_chunks);
    let seqs = song.iter().map(|x| x.1 << 16).collect();
    crate::newglobal::song_records(chunks, e, &song);
    Some((places, first, seqs))
}
