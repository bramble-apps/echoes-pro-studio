//! New global objects as Logic 13 makes them (batch R8, sample-files N68 / N69 against
//! N4x-baseline-E04-resaved):
//!
//! - N68, a project's first arrangement marker: a new global sequence (MSeq / Trak / EvSq id 0,
//!   header index 5: the tempo list's MSeq and Trak as they are, after the last TxSt) holding the
//!   marker's 3-unit 0x12 record; its name in a TxSq text (plus the empty id-0 one); a GenM
//!   (kind 5, id = highest GenM + 0x40000) with the arrangement title list (an NSKeyedArchiver
//!   plist Logic writes the same each time: assets/globals/arrangement-titles.bplist), and the
//!   same plist in the song options (SngO, nested a0280000 records: 1 > 3 > {5, -1} 2); one Song
//!   record in both UUID tables for the GenM and each text (newtrack.rs's layout; the sequence
//!   gets none).
//! - Song records for any new TxSq (N43's marker texts: 2 records, as Logic's Song grew 80 bytes).
//!
//! Not known (kept as the template has it): the u32 9 bytes before the end of the new MSeq
//! (Logic's N68 0x1516B5E0; newtrack.rs has the same field).

use crate::chunks::Chunk;
use crate::writeback::{current, not_undo, Edits};

/// The Song's first UUID table, payload offset (newtrack.rs: 0xEA8 with the header).
const SONG_TABLE: usize = 0xEA8 - 36;
const TABLE_END: [u8; 8] = [0x23, 0, 0, 0, 0xFF, 0xFF, 0xFF, 0xFF];
pub(crate) const GENM: u32 = 30;
pub(crate) const TXSQ: u32 = 32;
const TITLES: &[u8] = include_bytes!("../assets/globals/arrangement-titles.bplist");

fn rd32(b: &[u8], o: usize) -> u32 {
    u32::from_le_bytes(b[o..o + 4].try_into().unwrap())
}

/// A version-1 UUID's 60-bit timestamp (the second table's value).
fn timestamp(u: &[u8; 16]) -> u64 {
    ((u16::from_be_bytes([u[6], u[7]]) as u64 & 0x0FFF) << 48) | ((u16::from_be_bytes([u[4], u[5]]) as u64) << 32) | u32::from_be_bytes([u[0], u[1], u[2], u[3]]) as u64
}

/// One record per new object (type = its chunk header's index, id >> 16) in both of the Song's
/// UUID tables, each kept in (type, id) order. False: the Song has no tables.
pub(crate) fn song_records(chunks: &[Chunk], e: &mut Edits, recs: &[(u32, u32)]) -> bool {
    let Some(si) = chunks.iter().position(|c| c.is("Song")) else { return false };
    if recs.is_empty() {
        return true;
    }
    let mut song = current(e, chunks, si).to_vec();
    if song.len() < SONG_TABLE + 48 {
        return false;
    }
    let mut t1_end = SONG_TABLE;
    while song.get(t1_end..t1_end + 8).map(|w| w != TABLE_END).unwrap_or(false) {
        t1_end += 24;
    }
    let t2_start = t1_end + 24;
    let mut t2_end = t2_start;
    while song.get(t2_end..t2_end + 8).map(|w| w != TABLE_END).unwrap_or(false) {
        t2_end += 16;
    }
    if t2_end + 8 > song.len() {
        return false;
    }
    let mut t1: Vec<Vec<u8>> = song[SONG_TABLE..t1_end].chunks(24).map(<[u8]>::to_vec).collect();
    let mut t2: Vec<Vec<u8>> = song[t2_start..t2_end].chunks(16).map(<[u8]>::to_vec).collect();
    let salt = song.len() as u64 ^ chunks.len() as u64;
    for (n, (ty, id)) in recs.iter().enumerate() {
        let u = crate::newproj::fresh_v1(n as u64 + 1, salt.wrapping_add(*id as u64));
        let mut a = ty.to_le_bytes().to_vec();
        a.extend(id.to_le_bytes());
        let mut b = a.clone();
        a.extend(u);
        b.extend(timestamp(&u).to_le_bytes());
        t1.push(a);
        t2.push(b);
    }
    let key = |r: &Vec<u8>| (rd32(r, 0), rd32(r, 4));
    t1.sort_by_key(key);
    t2.sort_by_key(key);
    song.splice(t2_start..t2_end, t2.concat());
    song.splice(SONG_TABLE..t1_end, t1.concat());
    e.payload.insert(si, song);
    true
}

fn with_len(mut raw: Vec<u8>, pl: &[u8]) -> Vec<u8> {
    raw.truncate(36);
    raw[28..36].copy_from_slice(&(pl.len() as u64).to_le_bytes());
    raw.extend(pl);
    raw
}

/// A new global sequence (MSeq / Trak / EvSq, id 0) with header index `index` and these event
/// records, modelled on the tempo list's (id 0, index 3); None when the project has none.
pub(crate) fn global_sequence(chunks: &[Chunk], index: u16, records: &[u8]) -> Option<Vec<Vec<u8>>> {
    let m = (0..chunks.len()).find(|&i| chunks[i].is("MSeq") && chunks[i].id == 0 && chunks[i].index == 3 && not_undo(&chunks[i]))?;
    let (t, ev) = (chunks.get(m + 1)?, chunks.get(m + 2)?);
    if !t.is("Trak") || !ev.is("EvSq") {
        return None;
    }
    let mut ms = chunks[m].raw.to_vec();
    ms[6..8].copy_from_slice(&index.to_le_bytes());
    let mut evs = ev.raw[..36].to_vec();
    evs[6..8].copy_from_slice(&index.to_le_bytes());
    let mut pl = records.to_vec();
    pl.extend(crate::writeback::end_unit(ev.payload));
    Some(vec![ms, t.raw.to_vec(), with_len(evs, &pl)])
}

/// Where a new global sequence goes: after the last TxSt (N68), else after the tempo list.
pub(crate) fn global_sequence_at(chunks: &[Chunk]) -> Option<usize> {
    (0..chunks.len()).rev().find(|&i| chunks[i].is("TxSt") && not_undo(&chunks[i])).or_else(|| (0..chunks.len()).find(|&i| chunks[i].is("EvSq") && chunks[i].id == 0 && chunks[i].index == 3))
}

fn genm_titles(chunks: &[Chunk], id: u32) -> Vec<u8> {
    let mut pl = vec![0u8; 36];
    pl[8] = 5;
    pl[16..24].fill(0xFF);
    pl[28..32].copy_from_slice(&(TITLES.len() as u32).to_le_bytes());
    pl.extend(TITLES);
    let n = pl.len() as u64;
    pl[..8].copy_from_slice(&n.to_le_bytes());
    let head = chunks.iter().rev().find(|c| c.is("GenM") && not_undo(c)).map(|c| c.raw[..36].to_vec()).unwrap_or_else(|| {
        let mut h = vec![0u8; 36];
        h[..4].copy_from_slice(b"MneG");
        h[4] = 1;
        h[6] = 0x1E;
        h[14..22].fill(0xFF);
        h[22] = 2;
        h[26] = 2;
        h
    });
    let mut h = head;
    h[8..12].copy_from_slice(&id.to_le_bytes());
    with_len(h, &pl)
}

/// A nested song-option record: a0280000, u16 type, 99ed, u32 size (with these 16 bytes), u32 count.
fn sngo_rec(ty: u16, count: u32, body: &[u8]) -> Vec<u8> {
    let mut r = vec![0xA0, 0x28, 0, 0];
    r.extend(ty.to_le_bytes());
    r.extend([0x99, 0xED]);
    r.extend(((body.len() + 16) as u32).to_le_bytes());
    r.extend(count.to_le_bytes());
    r.extend(body);
    r
}

/// The song options with the arrangement title list (N68), when they hold nothing yet.
fn sngo_titles(pl: &[u8]) -> Option<Vec<u8>> {
    if pl.len() != 32 || pl[16..20] != [0xA0, 0x28, 0, 0] || rd32(pl, 28) != 0 {
        return None;
    }
    let mut leaf = (TITLES.len() as u32).to_le_bytes().to_vec();
    leaf.extend(TITLES);
    let mut mid = vec![5, 0, 0, 0, 0xFF, 0xFF, 0xFF, 0xFF];
    mid.extend(sngo_rec(2, 1, &leaf));
    let body = sngo_rec(1, 1, &sngo_rec(3, 0, &mid));
    let mut out = vec![0u8; 16];
    out[..8].copy_from_slice(&((body.len() + 16) as u64).to_le_bytes());
    out.extend(body);
    Some(out)
}

/// A project's first arrangement marker (N68): the list's sequence, the title list in a GenM and
/// in the song options. `records`: the list's marker records. False: no template to make them.
pub(crate) fn first_arrangement(chunks: &[Chunk], e: &mut Edits, records: &[u8], song: &mut Vec<(u32, u32)>) -> bool {
    let (Some(seq), Some(at)) = (global_sequence(chunks, 5, records), global_sequence_at(chunks)) else { return false };
    e.after.entry(at).or_default().extend(seq);
    let titled = chunks.iter().any(|c| c.is("GenM") && not_undo(c) && c.payload.get(8) == Some(&5));
    if !titled {
        let id = chunks.iter().filter(|c| c.is("GenM") && not_undo(c)).map(|c| c.id + 0x4_0000).max().unwrap_or(0);
        let at = (0..chunks.len()).rev().find(|&i| chunks[i].is("GenM") && not_undo(&chunks[i])).or_else(|| (0..chunks.len()).rev().find(|&i| chunks[i].is("TxSq") && not_undo(&chunks[i])));
        if let Some(at) = at {
            e.after.entry(at).or_default().push(genm_titles(chunks, id));
            song.push((GENM, id >> 16));
        }
        if let Some(i) = chunks.iter().position(|c| c.is("SngO") && not_undo(c)) {
            if let Some(pl) = sngo_titles(current(e, chunks, i)) {
                e.payload.insert(i, pl);
            }
        }
    }
    true
}
