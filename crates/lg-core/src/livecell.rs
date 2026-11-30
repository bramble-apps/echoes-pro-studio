//! A new empty MIDI cell in the Live Loops grid (right-click an empty slot ▸ Create MIDI Cell),
//! as Logic 13 writes it: N64a-baseline-E23-resaved -> N64 (alternative 001, row 0 scene 2):
//!
//! - A `Clip` (85 bytes, Logic's N64 one) among the Clips in id order: id = the lowest free Clip id
//!   (a multiple of 0x40000; N64a had 0, 4, 8, 0x10 -> 0xC), payload u32 @16 = its sequence >> 16.
//! - Its sequence: a track-type MSeq (index 23, named after the row's channel object, "Inst 1"),
//!   with one Trak record (58 bytes: u32 @44 the row's channel object, a fresh UUID @60) and the
//!   empty Trak, and an empty EvSq: id = the first free sequence id (0x340000), after the sequence
//!   below it. The MSeq's u32 0xD8 bytes after its (even-length) name = its id >> 16.
//! - The cell slot (GAdd -3, index row × scenes + scene): the Clip id >> 16 and flag 1.
//! - Song: the records for the Clip (type 7) and the sequence (type 23) — N64a already had both
//!   with zero UUIDs (Logic reserves them), so they get a UUID and its timestamp; absent ones are
//!   added.
//!
//! Not written: the track list MSeq's @0xCB / @0xCF / @0x110 (N64 changed them as the grid was
//! shown), the template's EvSq header u16 @0xE (0xE4; differs per sequence, not understood: kept),
//! the u32 9 bytes before the MSeq's end (as newglobal.rs).

use crate::newtrack::{split, Fresh};

const TEMPLATE: &[u8] = include_bytes!("../assets/liveloops/new-midi-cell.bin");
const TABLE_END: [u8; 8] = [0x23, 0, 0, 0, 0xFF, 0xFF, 0xFF, 0xFF];
const SONG_TABLE: usize = 0xEA8;

fn is(c: &[u8], t: &str) -> bool {
    [c[3], c[2], c[1], c[0]] == t.as_bytes()[..4]
}

fn rd32(b: &[u8], o: usize) -> u32 {
    u32::from_le_bytes(b[o..o + 4].try_into().unwrap())
}

fn id(c: &[u8]) -> u32 {
    rd32(c, 8)
}

fn fix_len(c: &mut Vec<u8>) {
    let n = (c.len() - 36) as u64;
    c[28..36].copy_from_slice(&n.to_le_bytes());
}

fn timestamp(u: &[u8; 16]) -> u64 {
    ((u16::from_be_bytes([u[6], u[7]]) as u64 & 0x0FFF) << 48) | ((u16::from_be_bytes([u[4], u[5]]) as u64) << 32) | u32::from_be_bytes([u[0], u[1], u[2], u[3]]) as u64
}

fn gadd(c: &[u8]) -> Option<(i32, u32)> {
    (is(c, "GAdd") && c.len() >= 22).then(|| (i32::from_le_bytes(c[14..18].try_into().unwrap()), rd32(c, 18)))
}

/// `data` with an empty MIDI cell at (`row`, `scene`); None: the slot isn't there or not empty,
/// or the file isn't as expected.
pub fn add_midi_cell(data: &[u8], row: u32, scene: u32) -> Option<Vec<u8>> {
    crate::chunks::walk(data).ok()?;
    let mut cs = split(&data[24..]).ok()?;
    let tpl = split(TEMPLATE).expect("the cell template walks");
    let grid = cs.iter().find(|c| is(c, "Grid"))?;
    let scenes = rd32(grid, 36 + 16).max(1);
    let slot = cs.iter().position(|c| gadd(c) == Some((-3, row * scenes + scene)))?;
    if rd32(&cs[slot], 36) != u32::MAX {
        return None;
    }
    let channel = rd32(cs.iter().find(|c| gadd(c) == Some((-4, row)))?, 36);
    let name = cs.iter().rev().filter(|c| is(c, "Envi") && id(c) >> 16 == channel && c.len() > 0xC4).find_map(|c| crate::chunks::short_string(&c[36..], 0xC2 - 36))?;
    let mut fresh = Fresh { salt: data.len() as u64 ^ ((row as u64) << 32) ^ scene as u64, n: 0 };

    // ids
    let clips: Vec<u32> = cs.iter().filter(|c| is(c, "Clip")).map(|c| id(c) >> 16).collect();
    let clip = (0..0x4000u32).map(|k| k * 4).find(|k| !clips.contains(k))?;
    let used: std::collections::HashSet<u32> = cs.iter().filter(|c| is(c, "MSeq") || is(c, "Trak") || is(c, "EvSq")).map(|c| id(c) & 0xFFFF_0000).collect();
    let seq = (1..0x4000u32).map(|k| k << 18).find(|i| !used.contains(i))?;

    // the Clip
    let mut cl = tpl[0].clone();
    cl[8..12].copy_from_slice(&(clip << 16).to_le_bytes());
    cl[36 + 16..36 + 20].copy_from_slice(&(seq >> 16).to_le_bytes());
    // (in id order: N64's 0xC between 8 and 0x10)
    let at = match cs.iter().position(|c| is(c, "Clip") && id(c) >> 16 > clip) {
        Some(k) => k,
        None => cs.iter().rposition(|c| is(c, "Clip"))? + 1,
    };
    cs.insert(at, cl);

    // its sequence
    let mut ms = tpl[1].clone();
    let mut pl = crate::morewrites::set_mseq_name(&ms[36..], &name)?;
    let end = 18 + name.len() + (name.len() & 1);
    pl.get(end + 0xD8..end + 0xDC)?;
    pl[end + 0xD8..end + 0xDC].copy_from_slice(&(seq >> 16).to_le_bytes());
    ms.truncate(36);
    ms.extend(pl);
    fix_len(&mut ms);
    let mut tr = tpl[2].clone();
    tr[44..48].copy_from_slice(&channel.to_le_bytes());
    tr[60..76].copy_from_slice(&fresh.next());
    let mut tri = vec![ms, tr, tpl[3].clone(), tpl[4].clone()];
    for c in tri.iter_mut() {
        c[8..12].copy_from_slice(&seq.to_le_bytes());
    }
    let below = used.iter().copied().filter(|&u| u < seq).max().unwrap_or(0);
    let at = cs.iter().rposition(|c| is(c, "EvSq") && id(c) & 0xFFFF_0000 == below)?;
    cs.splice(at + 1..at + 1, tri);

    // the slot
    let slot = cs.iter().position(|c| gadd(c) == Some((-3, row * scenes + scene)))?;
    cs[slot][36..40].copy_from_slice(&clip.to_le_bytes());
    cs[slot][40] = 1;

    // the Song's records
    let mut add = Vec::new();
    {
        let song = cs.iter_mut().find(|c| is(c, "Song"))?;
        let mut t1_end = SONG_TABLE;
        while song.get(t1_end..t1_end + 8)? != TABLE_END {
            t1_end += 24;
        }
        let t2 = t1_end + 24;
        let mut t2_end = t2;
        while song.get(t2_end..t2_end + 8)? != TABLE_END {
            t2_end += 16;
        }
        for (ty, i) in [(7u32, clip), (23, seq >> 16)] {
            let a = (SONG_TABLE..t1_end).step_by(24).find(|&o| rd32(song, o) == ty && rd32(song, o + 4) == i);
            let b = (t2..t2_end).step_by(16).find(|&o| rd32(song, o) == ty && rd32(song, o + 4) == i);
            match (a, b) {
                (Some(a), Some(b)) => {
                    if song[a + 8..a + 24].iter().all(|x| *x == 0) {
                        let u = fresh.next();
                        song[a + 8..a + 24].copy_from_slice(&u);
                        song[b + 8..b + 16].copy_from_slice(&timestamp(&u).to_le_bytes());
                    }
                }
                _ => add.push((ty, i, fresh.next())),
            }
        }
    }
    if !add.is_empty() {
        let song = crate::newtrack::song_records(&mut cs, &add).ok()?;
        fix_len(song);
    }
    let body = cs.concat();
    let mut out = data[..24].to_vec();
    out[0x10..0x14].copy_from_slice(&(body.len() as u32).to_le_bytes());
    out.extend(body);
    Some(out)
}
