//! A new track (Track ▸ New Software Instrument Track / New Audio Track) written into a Logic 13
//! ProjectData the way Logic 13.0 writes it, as a pure function on the file's bytes; also the
//! tracks put in a new order (`reorder_tracks`).
//!
//! Decoded from Logic's own saves (sample-files: E00 + one instrument track = N01, N01 + one
//! more = N01b, E00 + one mono audio track = N02, N02 + one more = N02b; N00 = E00 saved again
//! with no change, the baseline for what every save rewrites; format-analysis NEW-TRACK.txt).
//! What one more track is, object by object:
//!
//! - Channel strip (AuCO list 0x240000, ordered by type @0x28 and number @0x2A): the new strip
//!   is put in after the type's last strip used by a track (Inst: after Inst 1; Audio: first
//!   when no audio track has one yet) and every later strip of the type moves one number up with
//!   its content and UUID (the Click strip, Inst 2 -> Inst 3; Preview, Audio 3 -> Audio 4):
//!   number, name, nothing else. The u16 serial @0xE of every later AuCO / AuCU goes one up.
//!   The new strip: Logic's (N01 Inst 2 / N02 Audio 1), its number (and, Inst, u16 @0xA4), a
//!   fresh UUID; an instrument strip's 5 units (AuCU: the Deluxe Classic patch, N01) follow it
//!   with fresh UUIDs, the instrument unit's plist naming the strip's Envi (int @0x3A3).
//! - AuCn 0x240000: u16 @0x3E (all strips) and the type's count (u16 @0x40 + 2 × (type - 0x40))
//!   one more, one more `01 00 00 00` at the end.
//! - Envi (the mixer object, after the last Envi): id = highest Envi id + 0x40000, u32 @0x34 =
//!   id >> 16, the name (u16 length @0xC2), byte @0x74 = 1 (selected; the one selected before
//!   goes to 0 and gets bit 0x02 in byte @0x51), x @0x76 = the last same-kind track strip's + 64
//!   (none: the leftmost strip's), column byte after the name (even) = the last one's + 1 (none:
//!   1), audio: that byte + 3 = the strip's number (its input), its strip's UUID in the last 16
//!   bytes. The other mixer objects (byte @0x75 = 0x11) at or right of the new x move right
//!   (instrument 68, audio 66: as Logic did; why the two differ isn't known) and their column
//!   one up when at or after the new one.
//! - Track list (Trak chunks of MSeq 0x40000): a record after the selected track (selected =
//!   payload byte 0x28 bit 0x20), the rows below one down (header u32 @18). The list's MSeq: the
//!   u32 10 bytes after its name 60 more (60 per row); audio: the byte 164 after the name |= 1
//!   and the 0x54 at 123 cleared.
//! - Channel list (Trak chunks of MSeq 0x80000, in mixer x order): a record before the first
//!   strip at or right of the new x; its MSeq likewise 60 more. The Track Automation Root Folder
//!   (EvSq 0x80000) places one more "*Automation" sequence (MSeq / Trak / EvSq, the first free
//!   sequence id, after the sequence below it): record @16 the channel, @20 its row in the
//!   channel list (1-based; every record's row and every such MSeq's i16 = -row follow the list).
//! - GenM (instrument tracks): the Library's patch choice, id = highest GenM id + 0x40000,
//!   payload u32 @12 = the channel. Its JSON is a Swift dictionary: Logic writes its keys in a
//!   different order each time, so it can't be compared byte for byte.
//! - The MSeq / Trak / EvSq id 0x4000000 that Logic 13 adds to any project on its first save
//!   (N00), when it isn't there (as N00 has it).
//! - Song: one record for each new Envi / sequence / GenM (and that 0x4000000 sequence) in both
//!   UUID tables (from 0xEA8: 24-byte {u32 type = the object's header u16 @6, u32 id >> 16, UUID}
//!   to a {0x23, 0xFFFFFFFF} record; then 16-byte {type, id >> 16, u64 the UUID's timestamp} to
//!   the same end record; both in (type, id) order), u32 @0x82 = the new channel, u16 @0xF6 and
//!   u32 @0xFA = the selected track's number (1-based).
//!
//! The new track is selected, as in Logic. Every new object gets a fresh version-1 UUID.
//!
//! Not explained (left as the template has them, or not written):
//! - When the mixer objects still have Logic's older size (u16 @0x7A = 0x42, @0x7C = 0x10, as in
//!   E00), Logic's first new track rewrites it to 0x40 / 0x19B and puts 02 / FA in the u16s 10
//!   and 12 after the column byte, on every mixer object but the Master: done as observed (N01
//!   and N02), cause unknown.
//! - The track list's flag byte 0x2B bit 0x40: kept on the track selected before only when that
//!   one's payload u16 @2 bit 0 is set (instrument tracks), cleared on all others: fitted to the
//!   four samples, not understood.
//! - A u32 9 bytes before the end of each "*Automation" MSeq and of the 0x4000000 one (N01's new
//!   one 0x4FDC0F00, N01b's 0x110CC7F0; the same values in N02 / N02b): the template's is kept.
//! - Audio Envi u32 @0x1A6 (a float, different on each save); Song @0xAD, @0x102, @0x3B2, @0x3B6
//!   (change on saves without a new track as well); the AuCU UUIDs of strips Logic didn't touch
//!   (renewed on every save).
//! - N01b / N02b (a saved project opened again, one more track): Logic also changed the Click
//!   strip's AuCO (@0x74 00 -> 08; N01b @0xA4 01 -> 02), Inst 1's AuCO @0x75 and two of its
//!   units (5590 -> 339 and 1247 -> 1053 bytes) in N02b: not caused by the new track, not
//!   written.
//! - What E00 -> N00 shows for any first save (the Click strip's AuCO and units rebuilt, the
//!   Song's tables grown by 256 records) isn't done.
//! - Not in the samples, so not done: moving region placements when the track goes in above
//!   other tracks' rows; a project whose strips of the type are all used by tracks with no strip
//!   after them is fine, but an instrument channel id above 0xFF (the plist's 1-byte int) is
//!   refused.

use crate::project::TrackKind;

const STRIPS: u32 = 0x24_0000;
const TRACKS: u32 = 0x4_0000;
const CHANNELS: u32 = 0x8_0000;
const LOGIC13_SEQ: u32 = 0x400_0000;
/// The chunks Logic made for a new track (N01 / N02): AuCO, AuCU…, Envi, (GenM,) the track
/// list's and the channel list's Trak records, the "*Automation" MSeq / Trak / EvSq; then the
/// 80-byte placement record of that sequence in the automation folder.
fn instrument_tpl() -> &'static [u8] {
    let t = crate::tpl!("new-track/instrument.bin");
    if t.len() > PLACEMENT {
        return t;
    }
    // (no captured template: Studio's own records, genproj.rs)
    static OWN: std::sync::OnceLock<Vec<u8>> = std::sync::OnceLock::new();
    OWN.get_or_init(|| crate::genproj::instrument_track(0x1157_0A7E))
}
const AUDIO: &[u8] = include_bytes!("../assets/new-track/audio.bin");
/// The 0x4000000 MSeq / Trak / EvSq (N00).
const LOGIC13: &[u8] = include_bytes!("../assets/new-track/logic13-sequence.bin");
const PLACEMENT: usize = 80;
/// Where the Song's first UUID table starts.
const SONG_TABLE: usize = 0xEA8;
const TABLE_END: [u8; 8] = [0x23, 0, 0, 0, 0xFF, 0xFF, 0xFF, 0xFF];
const LAST_ROW: u32 = 0x7FFF_FFFF;

fn tag(c: &[u8]) -> [u8; 4] {
    [c[3], c[2], c[1], c[0]]
}

fn is(c: &[u8], t: &str) -> bool {
    tag(c) == t.as_bytes()[..4]
}

fn rd16(b: &[u8], o: usize) -> u16 {
    u16::from_le_bytes([b[o], b[o + 1]])
}

fn rd32(b: &[u8], o: usize) -> u32 {
    u32::from_le_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]])
}

fn wr16(b: &mut [u8], o: usize, v: u16) {
    b[o..o + 2].copy_from_slice(&v.to_le_bytes());
}

fn wr32(b: &mut [u8], o: usize, v: u32) {
    b[o..o + 4].copy_from_slice(&v.to_le_bytes());
}

fn id(c: &[u8]) -> u32 {
    rd32(c, 8)
}

/// The header's u16 @6 (the object's type in the Song's tables).
fn index(c: &[u8]) -> u16 {
    rd16(c, 6)
}

fn fix_len(c: &mut [u8]) {
    let n = (c.len() - 36) as u64;
    c[28..36].copy_from_slice(&n.to_le_bytes());
}

/// The chunks of `b`, which must end exactly at its end.
pub(crate) fn split(b: &[u8]) -> Result<Vec<Vec<u8>>, String> {
    let mut out = Vec::new();
    let mut p = 0;
    while p < b.len() {
        let h = b.get(p..p + 36).ok_or("a chunk is cut short")?;
        let n = u64::from_le_bytes(h[28..36].try_into().unwrap()) as usize;
        out.push(b.get(p..p + 36 + n).ok_or("a chunk is cut short")?.to_vec());
        p += 36 + n;
    }
    Ok(out)
}

/// Where a name stored as u16 length + text at `off` ends, rounded up to even.
pub(crate) fn name_end(c: &[u8], off: usize) -> usize {
    let e = off + 2 + rd16(c, off) as usize;
    e + (e & 1)
}

/// A channel strip of the list (an AuCO of 0x240000 that isn't a placeholder).
pub(crate) fn is_strip(c: &[u8]) -> bool {
    is(c, "AuCO") && id(c) == STRIPS && c.len() > 0x60
}

/// A strip's own UUID: the 16 bytes after the 0xFF marker 48 bytes before its end.
pub(crate) fn strip_uuid(c: &[u8]) -> Option<[u8; 16]> {
    let o = c.len().checked_sub(48)?;
    (c[o - 1] == 0xFF).then(|| c[o..o + 16].try_into().unwrap())
}

/// A strip's number and name ("Inst 3" for number 2).
fn set_strip_number(c: &mut [u8], n: u8) {
    c[0x2A] = n;
    let field = &c[0x61..0x70];
    let len = field.iter().position(|b| *b == 0).unwrap_or(field.len());
    let prefix = field[..len].rsplit(|b| *b == b' ').nth(1).map(<[u8]>::to_vec).unwrap_or_default();
    let mut text = prefix;
    text.push(b' ');
    text.extend((n as u32 + 1).to_string().bytes());
    text.resize(15, 0);
    c[0x61..0x70].copy_from_slice(&text);
}

/// The offsets of Logic's version-1 UUIDs in a template chunk (time_hi 0x11F1, the variant
/// bits, mostly non-zero bytes).
pub(crate) fn uuid_spots(c: &[u8]) -> Vec<usize> {
    let mut out = Vec::new();
    let mut o = 36;
    while o + 16 <= c.len() {
        let w = &c[o..o + 16];
        if w[6..8] == [0x11, 0xF1] && w[8] & 0xC0 == 0x80 && w.iter().filter(|b| **b != 0).count() >= 10 {
            out.push(o);
            o += 16;
        } else {
            o += 1;
        }
    }
    out
}

/// A version-1 UUID's 60-bit timestamp.
fn timestamp(u: &[u8; 16]) -> u64 {
    ((u16::from_be_bytes([u[6], u[7]]) as u64 & 0x0FFF) << 48) | ((u16::from_be_bytes([u[4], u[5]]) as u64) << 32) | u32::from_be_bytes([u[0], u[1], u[2], u[3]]) as u64
}

pub(crate) struct Fresh {
    pub(crate) salt: u64,
    pub(crate) n: u64,
}

impl Fresh {
    pub(crate) fn next(&mut self) -> [u8; 16] {
        self.n += 1;
        crate::newproj::fresh_v1(self.n, self.salt)
    }
}

/// The template's parts.
struct Model {
    strip: Vec<u8>,
    units: Vec<Vec<u8>>,
    envi: Vec<u8>,
    genm: Option<Vec<u8>>,
    track: Vec<u8>,
    channel: Vec<u8>,
    sequence: Vec<Vec<u8>>,
    placement: Vec<u8>,
}

fn model(inst: bool, tpl: &[u8]) -> Model {
    let raw = if inst { tpl } else { AUDIO };
    let (chunks, placement) = raw.split_at(raw.len() - PLACEMENT);
    let mut cs = split(chunks).expect("the new-track template walks").into_iter();
    let strip = cs.next().unwrap();
    let mut rest: Vec<Vec<u8>> = cs.collect();
    let n_units = rest.iter().take_while(|c| is(c, "AuCU")).count();
    let units: Vec<Vec<u8>> = rest.drain(..n_units).collect();
    let envi = rest.remove(0);
    let genm = is(&rest[0], "GenM").then(|| rest.remove(0));
    let track = rest.remove(0);
    let channel = rest.remove(0);
    Model { strip, units, envi, genm, track, channel, sequence: rest, placement: placement.to_vec() }
}

/// The Trak chunks of the list MSeq `list` (header u16 @6 = 23): (the MSeq's index, the Trak
/// indices).
pub(crate) fn trak_list(cs: &[Vec<u8>], list: u32) -> Option<(usize, Vec<usize>)> {
    let m = cs.iter().position(|c| is(c, "MSeq") && index(c) == 23 && id(c) == list)?;
    let traks = (m + 1..cs.len()).take_while(|&k| is(&cs[k], "Trak") && id(&cs[k]) == list).collect();
    Some((m, traks))
}

/// A list record (not the list's last, empty entry): its payload.
pub(crate) fn is_record(c: &[u8]) -> bool {
    c.len() == 36 + 58
}

/// Adds one new track at the end of the selection (below the selected track) and selects it:
/// a software-instrument track (Logic's default patch, Deluxe Classic) or a mono audio track,
/// named `name`. The project must be a Logic 13 ProjectData with a track list.
pub fn add_track(data: &[u8], kind: TrackKind, name: &str) -> Result<Vec<u8>, String> {
    add_track_with(data, kind, name, instrument_tpl())
}

/// `add_track` with the instrument-track records given (`genproj::instrument_track`, or Logic's captured ones).
pub fn add_track_with(data: &[u8], kind: TrackKind, name: &str, instrument: &[u8]) -> Result<Vec<u8>, String> {
    let inst = match kind {
        TrackKind::Instrument => true,
        TrackKind::Audio => false,
        TrackKind::Drummer => return Err("a new Drummer track isn't supported".into()),
    };
    crate::chunks::walk(data).map_err(|e| e.to_string())?;
    let mut cs = split(&data[24..])?;
    let m = model(inst, instrument);
    let typ: u8 = if inst { 0x43 } else { 0x40 };
    let mut fresh = Fresh { salt: name.bytes().fold(data.len() as u64, |h, b| h.wrapping_mul(131).wrapping_add(b as u64)), n: 0 };

    // --- who is what ---------------------------------------------------------------------------
    let strip_of: std::collections::HashMap<[u8; 16], (u8, u8)> = cs.iter().filter(|c| is_strip(c)).filter_map(|c| Some((strip_uuid(c)?, (c[0x28], c[0x2A])))).collect();
    let envi_strip = |c: &[u8]| -> Option<(u8, u8)> { strip_of.get(&<[u8; 16]>::try_from(&c[c.len() - 16..]).ok()?).copied() };
    let is_mixer = |c: &[u8]| is(c, "Envi") && c.len() >= 0xD0 && c[0x75] == 0x11;
    let (_, list) = trak_list(&cs, TRACKS).ok_or("the project has no track list")?;
    let track_channels: Vec<u32> = list.iter().filter(|&&k| is_record(&cs[k]) && cs[k][36] == 1).map(|&k| rd32(&cs[k], 44)).collect();
    if track_channels.is_empty() {
        return Err("the track list has no tracks".into());
    }
    let same: Vec<usize> = (0..cs.len()).filter(|&k| is_mixer(&cs[k]) && track_channels.contains(&(id(&cs[k]) >> 16)) && envi_strip(&cs[k]).is_some_and(|s| s.0 == typ)).collect();
    let number = same.iter().filter_map(|&k| envi_strip(&cs[k])).map(|s| s.1 + 1).max().unwrap_or(0);
    let channel_id = cs.iter().filter(|c| is(c, "Envi")).map(|c| id(c)).max().ok_or("no Envi")? + 0x4_0000;
    let ch = channel_id >> 16;
    if inst && ch > 0xFF {
        return Err("too many channel objects for the instrument template".into());
    }
    let strip_uuid_new = fresh.next();

    // --- the strip list ----------------------------------------------------------------------
    let first = cs.iter().position(|c| is_strip(c) && c[0x28] == typ && c[0x2A] >= number).ok_or("the strip list has no strip of the type to follow")?;
    let serial = rd16(&cs[first], 0xE);
    for c in cs[first..].iter_mut() {
        if (is(c, "AuCO") || is(c, "AuCU")) && id(c) == STRIPS {
            let s = rd16(c, 0xE);
            wr16(c, 0xE, s.wrapping_add(1));
            if is_strip(c) && c[0x28] == typ {
                let n = c[0x2A];
                set_strip_number(c, n + 1);
            }
        }
    }
    let mut strip = m.strip.clone();
    wr16(&mut strip, 0xE, serial);
    set_strip_number(&mut strip, number);
    if inst {
        wr16(&mut strip, 0xA4, number as u16);
    }
    let o = strip.len() - 48;
    strip[o..o + 16].copy_from_slice(&strip_uuid_new);
    let mut new_chunks = vec![strip];
    for (k, unit) in m.units.iter().enumerate() {
        let mut u = unit.clone();
        wr16(&mut u, 0xE, serial);
        for o in uuid_spots(unit) {
            u[o..o + 16].copy_from_slice(&fresh.next());
        }
        // (the instrument's unit: its plist's int 0x10 nn names the strip's Envi)
        if k == 2 && inst {
            if u.get(0x3A2..0x3A4) != Some(&[0x10, 0x5C][..]) {
                return Err("the instrument template's channel field moved".into());
            }
            u[0x3A3] = ch as u8;
        }
        new_chunks.push(u);
    }
    cs.splice(first..first, new_chunks);
    let aucn = cs.iter_mut().find(|c| is(c, "AuCn") && id(c) == STRIPS && c.len() > 0x50).ok_or("no AuCn")?;
    let total = rd16(aucn, 0x3E);
    wr16(aucn, 0x3E, total + 1);
    let at = 0x40 + 2 * (typ - 0x40) as usize;
    let count = rd16(aucn, at);
    wr16(aucn, at, count + 1);
    aucn.extend_from_slice(&1u32.to_le_bytes());
    fix_len(aucn);

    // --- the mixer objects --------------------------------------------------------------------
    let column = |c: &[u8]| name_end(c, 0xC2);
    let old_x: std::collections::HashMap<u32, u16> = cs.iter().filter(|c| is_mixer(c)).map(|c| (id(c) >> 16, rd16(c, 0x76))).collect();
    // (indices from before the splice: the Envi come after the strips, so they moved by the
    // inserted count)
    let moved = 1 + m.units.len();
    let same: Vec<usize> = same.into_iter().map(|k| if k >= first { k + moved } else { k }).collect();
    let (new_x, new_col) = if same.is_empty() {
        (cs.iter().filter(|c| is_mixer(c)).map(|c| rd16(c, 0x76)).min().unwrap_or(9), 1u8)
    } else {
        (same.iter().map(|&k| rd16(&cs[k], 0x76)).max().unwrap() + 64, same.iter().map(|&k| cs[k][column(&cs[k])]).max().unwrap() + 1)
    };
    let shift: u16 = if inst { 68 } else { 66 };
    let strip_types: Vec<Option<u8>> = cs.iter().map(|c| if is_mixer(c) { envi_strip(c).map(|s| s.0) } else { None }).collect();
    for (c, t) in cs.iter_mut().zip(strip_types) {
        if !is_mixer(c) {
            continue;
        }
        let p = column(c);
        if rd16(c, 0x7A) == 0x42 && rd16(c, 0x7C) == 0x10 {
            wr16(c, 0x7A, 0x40);
            wr16(c, 0x7C, 0x19B);
            if t != Some(0x46) && rd16(c, p + 10) == 0 && rd16(c, p + 12) == 0 {
                wr16(c, p + 10, 2);
                wr16(c, p + 12, 0xFA);
            }
        }
        let x = rd16(c, 0x76);
        if x >= new_x {
            wr16(c, 0x76, x + shift);
        }
        if c[p] >= new_col {
            c[p] += 1;
        }
        if c[0x74] == 1 {
            c[0x74] = 0;
            c[0x51] |= 2;
        }
    }
    let mut envi = m.envi.clone();
    let end = name_end(&envi, 0xC2);
    let mut nm = (name.len() as u16).to_le_bytes().to_vec();
    nm.extend_from_slice(name.as_bytes());
    if name.len() & 1 == 1 {
        nm.push(0);
    }
    envi.splice(0xC2..end, nm);
    wr32(&mut envi, 8, channel_id);
    wr32(&mut envi, 0x34, ch);
    wr16(&mut envi, 0x76, new_x);
    let p = column(&envi);
    envi[p] = new_col;
    if !inst {
        envi[p + 3] = number;
    }
    envi[0x74] = 1;
    let n = envi.len();
    envi[n - 16..].copy_from_slice(&strip_uuid_new);
    fix_len(&mut envi);
    let mut last = cs.iter().rposition(|c| is(c, "Envi")).unwrap();
    while cs.get(last + 1).is_some_and(|c| is(c, "AuEv")) {
        last += 1;
    }
    cs.insert(last + 1, envi);

    // --- the track list -------------------------------------------------------------------------
    let (m40, list) = trak_list(&cs, TRACKS).unwrap();
    let tracks: Vec<usize> = list.iter().copied().filter(|&k| is_record(&cs[k]) && cs[k][36] == 1).collect();
    let after = tracks.iter().copied().rfind(|&k| cs[k][36 + 0x28] & 0x20 != 0).unwrap_or(*tracks.last().unwrap());
    for &k in &tracks {
        let r = &mut cs[k];
        if r[36 + 0x28] & 0x20 != 0 {
            if rd16(r, 38) & 1 == 0 {
                r[36 + 0x2B] &= !0x40;
            }
            let f = rd16(r, 38);
            wr16(r, 38, f & !1);
            r[36 + 0x28] &= !0x20;
        } else {
            r[36 + 0x2B] &= !0x40;
        }
    }
    let row = rd32(&cs[after], 18) + 1;
    for &k in list.iter().filter(|&&k| k > after) {
        let r = rd32(&cs[k], 18);
        if r != LAST_ROW {
            wr32(&mut cs[k], 18, r + 1);
        }
    }
    let mut t = m.track.clone();
    wr32(&mut t, 18, row);
    wr32(&mut t, 44, ch);
    t[60..76].copy_from_slice(&fresh.next());
    cs.insert(after + 1, t);
    {
        let ms = &mut cs[m40];
        let q = name_end(ms, 52);
        let h = rd32(ms, q + 10);
        wr32(ms, q + 10, h + 60);
        if !inst {
            ms[q + 164] |= 1;
            if ms[q + 123] == 0x54 {
                ms[q + 123] = 0;
            }
        }
    }

    // --- the channel list and the automation folder ----------------------------------------------
    let (seq, seq_type) = channel_row(&mut cs, ch, new_x, &old_x, &m.channel, &m.placement, &m.sequence, &mut fresh)?;

    // --- GenM -------------------------------------------------------------------------------------
    let mut genm_id = None;
    if let Some(g) = &m.genm {
        let gid = cs.iter().filter(|c| is(c, "GenM")).map(|c| id(c) + 0x4_0000).max().unwrap_or(0);
        let mut g = g.clone();
        wr32(&mut g, 8, gid);
        wr32(&mut g, 48, ch);
        let at = cs.iter().rposition(|c| is(c, "GenM")).or_else(|| cs.iter().rposition(|c| is(c, "MSeq") || is(c, "Trak") || is(c, "EvSq"))).unwrap();
        cs.insert(at + 1, g);
        genm_id = Some(gid);
    }

    // --- Logic 13's 0x4000000 sequence ------------------------------------------------------------
    let mut l13 = None;
    if !cs.iter().any(|c| is(c, "MSeq") && id(c) == LOGIC13_SEQ) {
        let tri = split(LOGIC13).expect("the 0x4000000 template walks");
        l13 = Some(index(&tri[0]));
        let at = cs.iter().rposition(|c| is(c, "MSeq") || is(c, "Trak") || is(c, "EvSq")).unwrap();
        cs.splice(at + 1..at + 1, tri);
    }

    // --- the Song -------------------------------------------------------------------------------
    let mut new_records: Vec<(u32, u32, [u8; 16])> = vec![(20, ch, fresh.next()), (seq_type as u32, seq >> 16, fresh.next())];
    if let Some(g) = genm_id {
        new_records.push((30, g >> 16, fresh.next()));
    }
    if let Some(t) = l13 {
        new_records.push((t as u32, LOGIC13_SEQ >> 16, fresh.next()));
    }
    let song = song_records(&mut cs, &new_records)?;
    wr32(song, 0x82, ch);
    wr16(song, 0xF6, (row + 1) as u16);
    wr32(song, 0xFA, row + 1);
    fix_len(song);

    let body = cs.concat();
    let mut out = data[..24].to_vec();
    out[0x10..0x14].copy_from_slice(&(body.len() as u32).to_le_bytes());
    out.extend(body);
    Ok(out)
}

/// The channel list record of new channel `ch` (mixer x `new_x`; `old_x`: the mixer objects' x
/// before the new one), the rows below renumbered, and its "*Automation" sequence placed in the
/// Track Automation folder (shared by a new track and a new aux). Returns the sequence id and
/// its type.
#[allow(clippy::too_many_arguments)]
pub(crate) fn channel_row(cs: &mut Vec<Vec<u8>>, ch: u32, new_x: u16, old_x: &std::collections::HashMap<u32, u16>, channel: &[u8], placement: &[u8], sequence: &[Vec<u8>], fresh: &mut Fresh) -> Result<(u32, u16), String> {
    let (m80, list) = trak_list(cs, CHANNELS).ok_or("the project has no channel list")?;
    let records: Vec<usize> = list.iter().copied().filter(|&k| is_record(&cs[k])).collect();
    let pos = records.iter().copied().find(|&k| old_x.get(&rd32(&cs[k], 44)).is_some_and(|x| *x >= new_x)).unwrap_or(*list.last().unwrap());
    let place_row = records.iter().filter(|&&k| k < pos).count() as u32;
    for &k in list.iter().filter(|&&k| k >= pos) {
        let r = rd32(&cs[k], 18);
        if r != LAST_ROW {
            wr32(&mut cs[k], 18, r + 1);
        }
    }
    let mut t = channel.to_vec();
    wr32(&mut t, 18, place_row);
    wr32(&mut t, 44, ch);
    t[60..76].copy_from_slice(&fresh.next());
    cs.insert(pos, t);
    {
        let ms = &mut cs[m80];
        let q = name_end(ms, 52);
        let h = rd32(ms, q + 10);
        wr32(ms, q + 10, h + 60);
    }
    let (_, list) = trak_list(cs, CHANNELS).unwrap();
    let rows: std::collections::HashMap<u32, u16> = list.iter().filter(|&&k| is_record(&cs[k])).map(|&k| (rd32(&cs[k], 44), rd32(&cs[k], 18) as u16 + 1)).collect();
    // the new automation sequence: the first free sequence id, after the sequence below it
    let used: std::collections::HashSet<u32> = cs.iter().filter(|c| is(c, "MSeq") || is(c, "Trak") || is(c, "EvSq")).map(|c| id(c) & 0xFFFF_0000).collect();
    let seq = (1..0x4000u32).map(|k| k << 18).find(|i| !used.contains(i)).ok_or("no free sequence id")?;
    let below = used.iter().copied().filter(|&u| u < seq).max().unwrap_or(0);
    let folder = cs.iter().rposition(|c| is(c, "EvSq") && id(c) == CHANNELS).ok_or("no automation folder")?;
    let mut seq_rows: Vec<(u32, u16)> = Vec::new();
    {
        let ev = &mut cs[folder];
        let mut o = 36;
        let mut end = ev.len();
        while o + 16 <= ev.len() {
            if ev[o] == 0xF1 {
                end = o;
                break;
            }
            let units = 1 + (o + 16..ev.len()).step_by(16).take_while(|&u| u + 16 <= ev.len() && ev[u + 7] & 0x80 != 0).count();
            if units >= 3 && (ev[o] == 0x20 || ev[o] == 0x24) {
                if let Some(r) = rows.get(&rd32(ev, o + 16)) {
                    wr16(ev, o + 20, *r);
                }
                seq_rows.push((rd32(ev, o + 32) << 16, rd16(ev, o + 20)));
            }
            o += 16 * units;
        }
        let mut pl = placement.to_vec();
        wr32(&mut pl, 16, ch);
        wr16(&mut pl, 20, rows[&ch]);
        wr32(&mut pl, 32, seq >> 16);
        ev.splice(end..end, pl);
        fix_len(ev);
    }
    for c in cs.iter_mut().filter(|c| is(c, "MSeq") && index(c) == 23) {
        if let Some(&(_, r)) = seq_rows.iter().find(|s| s.0 == id(c))
            && c.get(54..65) == Some(b"*Automation")
        {
            let q = name_end(c, 52);
            wr16(c, q + 212, (r as i16).wrapping_neg() as u16);
        }
    }
    let mut tri = sequence.to_vec();
    for c in tri.iter_mut() {
        wr32(c, 8, seq);
    }
    let q = name_end(&tri[0], 52);
    wr32(&mut tri[0], q + 204, ch);
    wr16(&mut tri[0], q + 212, (rows[&ch] as i16).wrapping_neg() as u16);
    let seq_type = index(&tri[0]);
    let at = cs.iter().rposition(|c| is(c, "EvSq") && id(c) & 0xFFFF_0000 == below).ok_or("no sequence to follow")?;
    cs.splice(at + 1..at + 1, tri);
    Ok((seq, seq_type))
}

/// One record per new object in both of the Song's UUID tables (in (type, id) order); the Song.
pub(crate) fn song_records<'a>(cs: &'a mut [Vec<u8>], new_records: &[(u32, u32, [u8; 16])]) -> Result<&'a mut Vec<u8>, String> {
    let song = cs.iter_mut().find(|c| is(c, "Song")).ok_or("no Song")?;
    if song.len() < SONG_TABLE + 48 {
        return Err("the Song has no object tables".into());
    }
    let mut t1_end = SONG_TABLE;
    while song.get(t1_end..t1_end + 8).ok_or("the Song's first table has no end")? != TABLE_END {
        t1_end += 24;
    }
    let mut t1: Vec<Vec<u8>> = song[SONG_TABLE..t1_end].chunks(24).map(<[u8]>::to_vec).collect();
    let t2_start = t1_end + 24;
    let mut t2_end = t2_start;
    while song.get(t2_end..t2_end + 8).ok_or("the Song's second table has no end")? != TABLE_END {
        t2_end += 16;
    }
    let mut t2: Vec<Vec<u8>> = song[t2_start..t2_end].chunks(16).map(<[u8]>::to_vec).collect();
    for (ty, i, u) in new_records {
        let mut a = ty.to_le_bytes().to_vec();
        a.extend(i.to_le_bytes());
        let mut b = a.clone();
        a.extend(u);
        b.extend(timestamp(u).to_le_bytes());
        t1.push(a);
        t2.push(b);
    }
    let key = |r: &Vec<u8>| (rd32(r, 0), rd32(r, 4));
    t1.sort_by_key(key);
    t2.sort_by_key(key);
    song.splice(t2_start..t2_end, t2.concat());
    song.splice(SONG_TABLE..t1_end, t1.concat());
    Ok(song)
}

/// The tracks put in a new order (E09 -> N04, the Drummer track dragged above the other):
/// `order[i]` = the track (row, from 0) that goes to row i. Logic rewrites the track list's
/// records in the new order (rows renumbered; payload u16 @2 bit 0 kept only on the selected
/// track: fitted to N04), the rows (1-based) of the region placements in the top folder (EvSq
/// 0x40000) and each placed MIDI region's MSeq i16 = -row (16 + 212 bytes after its name), and
/// the Song's selected-track number (u16 @0xF6, u32 @0xFA).
/// Not written (N04 has them; not understood): Song u32s @0x108 / @0x10C moved to @0x3C4 /
/// @0x3C8, Song @0x14F; the automated track's "*Automation" MSeq (2 bytes 0x132 / 0x139) and its
/// AuEv @0x39; Stereo Out's Envi u16 @0x1A8 (changes on saves). The rest of E09 -> N04 is what
/// every first Logic 13 save does (as E00 -> N00).
pub fn reorder_tracks(data: &[u8], order: &[usize]) -> Result<Vec<u8>, String> {
    crate::chunks::walk(data).map_err(|e| e.to_string())?;
    let mut cs = split(&data[24..])?;
    let (_, list) = trak_list(&cs, TRACKS).ok_or("the project has no track list")?;
    let tracks: Vec<usize> = list.iter().copied().filter(|&k| is_record(&cs[k]) && cs[k][36] == 1).collect();
    let mut sorted = order.to_vec();
    sorted.sort_unstable();
    if sorted != (0..tracks.len()).collect::<Vec<_>>() {
        return Err(format!("the order must name each of the {} tracks once", tracks.len()));
    }
    let first_row = rd32(&cs[tracks[0]], 18);
    let old: Vec<Vec<u8>> = tracks.iter().map(|&k| cs[k].clone()).collect();
    let mut new_row = vec![0usize; tracks.len()];
    let mut selected = None;
    for (n, &o) in order.iter().enumerate() {
        new_row[o] = n;
        let mut r = old[o].clone();
        wr32(&mut r, 18, first_row + n as u32);
        if r[36 + 0x28] & 0x20 != 0 {
            selected = Some(n);
        } else {
            let f = rd16(&r, 38);
            wr16(&mut r, 38, f & !1);
        }
        cs[tracks[n]] = r;
    }
    let folder = (*list.last().unwrap()..cs.len()).find(|&k| is(&cs[k], "EvSq") && id(&cs[k]) == TRACKS).ok_or("no track folder")?;
    let mut region_rows: Vec<(u32, u16)> = Vec::new();
    {
        let ev = &mut cs[folder];
        let mut o = 36;
        while o + 16 <= ev.len() && ev[o] != 0xF1 {
            let units = 1 + (o + 16..ev.len()).step_by(16).take_while(|&u| u + 16 <= ev.len() && ev[u + 7] & 0x80 != 0).count();
            if units >= 3 && (ev[o] == 0x20 || ev[o] == 0x24) {
                let row = rd16(ev, o + 20) as usize;
                if (1..=tracks.len()).contains(&row) {
                    let r = new_row[row - 1] as u16 + 1;
                    wr16(ev, o + 20, r);
                    if ev[o] == 0x20 {
                        region_rows.push((rd32(ev, o + 32) << 16, r));
                    }
                }
            }
            o += 16 * units;
        }
    }
    for c in cs.iter_mut().filter(|c| is(c, "MSeq") && index(c) == 23) {
        if let Some(&(_, r)) = region_rows.iter().find(|s| s.0 == id(c)) {
            let q = name_end(c, 52);
            wr16(c, q + 212, (r as i16).wrapping_neg() as u16);
        }
    }
    if let Some(n) = selected {
        let song = cs.iter_mut().find(|c| is(c, "Song")).ok_or("no Song")?;
        wr16(song, 0xF6, n as u16 + 1);
        wr32(song, 0xFA, n as u32 + 1);
    }
    let body = cs.concat();
    let mut out = data[..24].to_vec();
    out[0x10..0x14].copy_from_slice(&(body.len() as u32).to_le_bytes());
    out.extend(body);
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chunks::{self, Chunk};

    fn sample(name: &str) -> Option<Vec<u8>> {
        let home = std::env::var("HOME").ok()?;
        std::fs::read(std::path::Path::new(&home).join("research-private/sample-files").join(format!("{name}.logicx/Alternatives/000/ProjectData"))).ok()
    }

    /// A chunk's identity for lining two files up: tag and id; strips by type and number.
    fn key(c: &Chunk) -> (String, u32, u8, u8) {
        if is_strip(c.raw) {
            return (c.tag_str(), c.id, c.raw[0x28], c.raw[0x2A]);
        }
        (c.tag_str(), c.id, 0, 0)
    }

    /// A chunk with what differs between any two saves blanked: Logic's UUIDs (renewed on every
    /// save), the 1-byte save counters, the project's name in the track list's MSeq, and the
    /// fields listed as unexplained at the top of the module.
    fn masked(c: &Chunk) -> Vec<u8> {
        let mut r = c.raw.to_vec();
        for o in uuid_spots(c.raw) {
            r[o..o + 16].fill(0xEE);
        }
        if c.is("MSeq") {
            r[0x2C] = 0;
            if c.index == 23 || c.index == 25 {
                let n = r.len();
                r[n - 9..n - 5].fill(0);
            }
            if c.index == 23 && c.id == TRACKS {
                let e = name_end(&r, 52);
                r.drain(52..e);
                r[28..36].fill(0);
            }
        }
        if c.is("EvSq") {
            r[0xE] = 0;
        }
        if c.is("Envi") && r.len() >= 0x1AA && r[0x75] == 0x11 && strip_kind_audio(c) {
            r[0x1A6..0x1AA].fill(0);
        }
        if c.is("GenM") {
            r.truncate(36 + 0x20);
        }
        r
    }

    fn strip_kind_audio(c: &Chunk) -> bool {
        c.raw.len() == 507 && chunks::short_string(c.payload, 158).is_some_and(|n| n.starts_with("Audio"))
    }

    struct Song {
        head: Vec<u8>,
        t1: Vec<(u32, u32)>,
        t2: Vec<(u32, u32)>,
        tail: Vec<u8>,
    }

    fn song(c: &Chunk) -> Song {
        let s = c.raw;
        let mut o = SONG_TABLE;
        let mut t1 = Vec::new();
        while s[o..o + 8] != TABLE_END {
            t1.push((rd32(s, o), rd32(s, o + 4)));
            o += 24;
        }
        o += 24;
        let mut t2 = Vec::new();
        while s[o..o + 8] != TABLE_END {
            t2.push((rd32(s, o), rd32(s, o + 4)));
            o += 16;
        }
        let mut head = s[..SONG_TABLE].to_vec();
        for m in [0xAD, 0x102, 0x3B2, 0x3B6] {
            head[m] = 0;
        }
        Song { head, t1, t2, tail: s[o..].to_vec() }
    }

    /// The chunks (but the undo history) of `ours` and `logic` side by side: the differences
    /// left after masking, as (key, why).
    fn differences(ours: &[u8], logic: &[u8]) -> Vec<String> {
        let a: Vec<Chunk> = chunks::walk(ours).unwrap().into_iter().filter(|c| !c.is("USEl") && !c.is("UStk")).collect();
        let b: Vec<Chunk> = chunks::walk(logic).unwrap().into_iter().filter(|c| !c.is("USEl") && !c.is("UStk")).collect();
        let ka: Vec<_> = a.iter().map(key).collect();
        let kb: Vec<_> = b.iter().map(key).collect();
        if ka != kb {
            let only_a: Vec<_> = ka.iter().filter(|k| !kb.contains(k)).collect();
            let only_b: Vec<_> = kb.iter().filter(|k| !ka.contains(k)).collect();
            return vec![format!("chunk lists differ ({} vs {}): ours only {only_a:?}, Logic's only {only_b:?}", ka.len(), kb.len())];
        }
        let mut out = Vec::new();
        for (x, y) in a.iter().zip(&b) {
            if x.is("Song") {
                let (s, t) = (song(x), song(y));
                if s.head != t.head {
                    let at: Vec<usize> = (0..s.head.len()).filter(|&k| s.head[k] != t.head[k]).collect();
                    out.push(format!("Song head at {at:x?}"));
                }
                if s.t1 != t.t1 || s.t2 != t.t2 || s.tail != t.tail {
                    out.push(format!("Song tables {} / {} vs {} / {}", s.t1.len(), s.t2.len(), t.t1.len(), t.t2.len()));
                }
                continue;
            }
            if masked(x) != masked(y) {
                let (p, q) = (masked(x), masked(y));
                let at: Vec<usize> = (0..p.len().min(q.len())).filter(|&k| p[k] != q[k]).take(8).collect();
                out.push(format!("{:?} {} vs {} bytes, at {at:x?}", key(x), p.len(), q.len()));
            }
        }
        out
    }

    /// Logic's and ours, from the same file.
    fn check(from: &str, kind: TrackKind, name: &str, logic: &str, allowed: &[&str]) {
        let (Some(a), Some(b)) = (sample(from), sample(logic)) else { return };
        let ours = add_track(&a, kind, name).unwrap();
        let diffs = differences(&ours, &b);
        let left: Vec<&String> = diffs.iter().filter(|d| !allowed.iter().any(|a| d.starts_with(a))).collect();
        assert!(left.is_empty(), "{from} -> {logic}: {left:#?}");
        // and it reads back with one more track, of the kind and name
        let before = crate::project::read_project_data(&a).unwrap();
        let after = crate::project::read_project_data(&ours).unwrap();
        assert_eq!(after.tracks.len(), before.tracks.len() + 1);
        let t = &after.tracks[before.tracks.len()];
        assert_eq!((t.kind, t.name.as_str()), (kind, name));
    }

    #[test]
    fn new_instrument_track_as_logic_n01() {
        check("N00-E00-noop-resave", TrackKind::Instrument, "Deluxe Classic", "N01-new-instrument-track", &[]);
    }

    /// (N01b: Logic also changed the Click strip, Inst 4, on opening N01 again: see the top)
    #[test]
    fn third_instrument_track_as_logic_n01b() {
        check("N01-new-instrument-track", TrackKind::Instrument, "Deluxe Classic", "N01b-third-instrument-track", &["(\"AuCO\", 2359296, 67, 3)"]);
    }

    #[test]
    fn new_audio_track_as_logic_n02() {
        check("N00-E00-noop-resave", TrackKind::Audio, "Audio 1", "N02-new-audio-track", &[]);
    }

    /// (N02b: Logic also changed Inst 1's strip and units and the Click strip on opening N02
    /// again: see the top)
    #[test]
    fn second_audio_track_as_logic_n02b() {
        check("N02-new-audio-track", TrackKind::Audio, "Audio 2", "N02b-second-audio-track", &["(\"AuCO\", 2359296, 67, 0)", "(\"AuCO\", 2359296, 67, 1)", "(\"AuCU\", 2359296, 0, 0) 5590 vs 339", "(\"AuCU\", 2359296, 0, 0) 1247 vs 1053"]);
    }

    /// From E00 itself: what is left against N01 / N02 is what Logic's first save of E00 does
    /// anyway (E00 -> N00), nothing else.
    #[test]
    fn from_e00_only_the_first_save_differs() {
        let (Some(e00), Some(n00)) = (sample("E00-empty-1-SI-track"), sample("N00-E00-noop-resave")) else { return };
        let any_save: Vec<String> = differences(&e00, &n00);
        for (kind, name, logic) in [(TrackKind::Instrument, "Deluxe Classic", "N01-new-instrument-track"), (TrackKind::Audio, "Audio 1", "N02-new-audio-track")] {
            let Some(b) = sample(logic) else { return };
            let ours = add_track(&e00, kind, name).unwrap();
            // the same chunk kinds and counts as Logic's but the first save's
            let count = |d: &[u8]| {
                let mut m = std::collections::BTreeMap::new();
                for c in chunks::walk(d).unwrap().iter().filter(|c| !c.is("USEl") && !c.is("UStk")) {
                    *m.entry(c.tag_str()).or_insert(0i32) += 1;
                }
                m
            };
            let (co, cb, ce, cn) = (count(&ours), count(&b), count(&e00), count(&n00));
            for t in cb.keys().chain(co.keys()) {
                let get = |m: &std::collections::BTreeMap<String, i32>| m.get(t).copied().unwrap_or(0);
                assert_eq!(get(&co) - get(&ce), get(&cb) - get(&cn) + i32::from(matches!(t.as_str(), "MSeq" | "Trak" | "EvSq")), "{t}");
            }
            // and the strips other than the Click strip's (rebuilt by the first save) line up
            let diffs = differences(&ours, &b);
            assert!(!diffs.is_empty() && !any_save.is_empty());
            let a: Vec<Chunk> = chunks::walk(&ours).unwrap();
            let l: Vec<Chunk> = chunks::walk(&b).unwrap();
            let pick = |cs: &[Chunk], k: &(String, u32, u8, u8)| cs.iter().find(|c| &key(c) == k).map(masked);
            for c in a.iter().filter(|c| is_strip(c.raw) && !(c.raw[0x28] == 0x43 && c.raw[0x2A] == if kind == TrackKind::Instrument { 2 } else { 1 })) {
                assert_eq!(pick(&a, &key(c)), pick(&l, &key(c)), "{:?}", key(c));
            }
            for t in ["Envi", "Trak", "GenM", "AuCn"] {
                let mine: Vec<Vec<u8>> = a.iter().filter(|c| c.is(t)).map(masked).collect();
                let theirs: Vec<Vec<u8>> = l.iter().filter(|c| c.is(t)).map(masked).collect();
                assert_eq!(mine, theirs, "{t}");
            }
        }
    }

    /// A project with a region: its tracks and regions read back as they were, the new track
    /// after them; the file walks to its end; a second track goes on after the first.
    #[test]
    fn round_trip_with_regions() {
        let Some(e02) = sample("E02-4-notes") else { return };
        let before = crate::project::read_project_data(&e02).unwrap();
        assert!(before.tracks.iter().any(|t| !t.regions.is_empty()));
        let one = add_track(&e02, TrackKind::Instrument, "Piano").unwrap();
        let two = add_track(&one, TrackKind::Audio, "Audio 1").unwrap();
        for (data, n) in [(&one, 1), (&two, 2)] {
            chunks::walk(data).unwrap();
            assert_eq!(u32::from_le_bytes(data[0x10..0x14].try_into().unwrap()) as usize, data.len() - 24);
            let p = crate::project::read_project_data(data).unwrap();
            assert_eq!(p.tracks.len(), before.tracks.len() + n);
            for (a, b) in before.tracks.iter().zip(&p.tracks) {
                assert_eq!((a.name.as_str(), a.kind, a.channel, a.regions.len()), (b.name.as_str(), b.kind, b.channel, b.regions.len()));
                for (r, s) in a.regions.iter().zip(&b.regions) {
                    assert_eq!((r.start, r.length, &r.notes), (s.start, s.length, &s.notes));
                }
            }
            let t = &p.tracks[before.tracks.len()];
            assert_eq!((t.kind, t.name.as_str(), t.regions.len()), (TrackKind::Instrument, "Piano", 0));
        }
        let p = crate::project::read_project_data(&two).unwrap();
        let t = p.tracks.last().unwrap();
        assert_eq!((t.kind, t.name.as_str()), (TrackKind::Audio, "Audio 1"));
        // (E02's region sequence has 0x1C0000: the new track's automation took 0x200000)
        let cs = chunks::walk(&one).unwrap();
        assert!(cs.iter().any(|c| c.is("MSeq") && c.id == 0x20_0000 && c.payload.get(18..29) == Some(b"*Automation")));
    }

    /// E09 -> N04: what is left is the first Logic 13 save's (the Click strip rebuilt, the
    /// 0x4000000 sequence, the Song's tables) and the fields listed at `reorder_tracks`.
    #[test]
    fn reorder_as_logic_n04() {
        let (Some(e09), Some(n04)) = (sample("E09-drummer-region"), sample("N04-track-order-drummer-first")) else { return };
        let ours = reorder_tracks(&e09, &[1, 0]).unwrap();
        let a: Vec<Chunk> = chunks::walk(&ours).unwrap();
        let b: Vec<Chunk> = chunks::walk(&n04).unwrap();
        let pick = |cs: &[Chunk], t: &str, i: u32| -> Vec<Vec<u8>> { cs.iter().filter(|c| c.is(t) && c.id == i).map(masked).collect() };
        // the track list, the placements, the regions' sequences
        for (t, i) in [("Trak", TRACKS), ("EvSq", TRACKS), ("MSeq", 0x1C_0000), ("MSeq", 0x28_0000), ("Trak", CHANNELS), ("EvSq", CHANNELS), ("MSeq", TRACKS)] {
            assert_eq!(pick(&a, t, i), pick(&b, t, i), "{t} {i:x}");
        }
        let (s, t) = (song(&a[0]), song(&b[0]));
        assert_eq!((rd16(&s.head, 0xF6), rd32(&s.head, 0xFA)), (1, 1));
        assert_eq!((rd16(&s.head, 0xF6), rd32(&s.head, 0xFA)), (rd16(&t.head, 0xF6), rd32(&t.head, 0xFA)));
        // nothing else touched: every other chunk as E09 has it
        let e: Vec<Chunk> = chunks::walk(&e09).unwrap();
        assert_eq!(a.len(), e.len());
        let touched = |c: &Chunk| (c.is("Trak") || c.is("EvSq")) && c.id == TRACKS || c.is("MSeq") && [0x1C_0000, 0x28_0000].contains(&c.id) || c.is("Song");
        for (x, y) in a.iter().zip(&e) {
            assert!(touched(x) || x.raw == y.raw, "{:?}", key(x));
        }
        // and it reads back reordered with its regions
        let p0 = crate::project::read_project_data(&e09).unwrap();
        let p1 = crate::project::read_project_data(&ours).unwrap();
        let names = |p: &crate::Project| p.tracks.iter().map(|t| (t.name.clone(), t.regions.len())).collect::<Vec<_>>();
        let mut want = names(&p0);
        want.swap(0, 1);
        assert_eq!(names(&p1), want);
        assert!(reorder_tracks(&e09, &[0, 0]).is_err());
    }

    #[test]
    fn drummer_tracks_are_refused() {
        assert!(add_track(&[0; 30], TrackKind::Drummer, "x").is_err());
        assert!(add_track(b"not a project", TrackKind::Audio, "x").is_err());
    }

    #[test]
    fn templates_walk() {
        for inst in [true, false] {
            let m = model(inst, instrument_tpl());
            assert_eq!(m.units.len(), if inst { 5 } else { 0 });
            assert_eq!(m.genm.is_some(), inst);
            assert!(is(&m.envi, "Envi") && is(&m.track, "Trak") && is(&m.channel, "Trak") && m.sequence.len() == 3);
            assert_eq!(m.placement[0], 0x20);
            for u in &m.units {
                assert_eq!(uuid_spots(u).len(), 1);
            }
        }
        assert_eq!(split(LOGIC13).unwrap().len(), 3);
    }
}
