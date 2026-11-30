//! A track deleted (Track ▸ Delete Track) the way Logic 13.0 writes it, as a pure function on
//! the file's bytes: the inverse of newtrack.rs's add, as far as Logic undoes it.
//!
//! Decoded from N01 (two instrument tracks) -> N72 (track 2, empty, deleted); the emptied strip
//! is byte for byte the one in E09 -> N03 (the Drummer track deleted):
//!
//! - Channel strip: the AuCO stays (the list is complete per type, NEW-TRACK.txt (b)) but goes
//!   back to an unused strip: 201 bytes, its slot table (payload 0x83..0xAF) and UUID gone,
//!   @0x3C..0x3E 0, @0x72 bit 2 off, @0x74 0, @0x7A (in use) 0, @0x94 00 10, @0x9F 1, the tail
//!   as Logic's unused strip. Its plug-in units (the AuCU chunks after it) are removed.
//! - Envi (the mixer object) removed; the mixer objects (byte @0x75 = 0x11) right of it move 64
//!   left (newtrack.rs moved them 68 right for a new instrument track; the columns stay).
//! - Track list (Trak records of MSeq 0x40000): its record removed, the rows (header u32 @18, from 0)
//!   renumbered; the list's MSeq u32 10 bytes after its name 60 less.
//! - Channel list (Trak records of MSeq 0x80000): its record stays but moves to the front; the
//!   rows renumbered; the Track Automation folder (EvSq 0x80000) records' row (@20) and each
//!   "*Automation" MSeq's i16 (212 bytes after its name) = -row follow the list.
//! - GenM (the Library's patch choice, payload u32 @12 = the channel) removed.
//! - When the deleted track was selected, the track above it (else the one below) is: its track
//!   record u16 @2 bit 0 and byte @0x28 bit 0x20, its Envi @0x74 = 1, Song u16 @0xF6 / u32 @0xFA
//!   its row (1-based), u32 @0x82 its channel.
//! - The Song's UUID-table records of the deleted objects stay (N72's Song is as long as N01's).
//!
//! Not written: Logic's N72 also changed the Click strip's AuCO (@0x74, @0xA4) and Envi 0 @0x63,
//! as N01b did on a save without a deletion. A track with audio regions is refused.
//!
//! A track with MIDI regions (E09 -> N03, the Drummer): their placements leave the top folder
//! (EvSq 0x40000; the rows of placements below one up, with their MSeq -row), their sequences
//! (MSeq / Trak / EvSq) and generator mementos (GenM kind 0x17, u32 @12 = the sequence >> 16)
//! go; a Drummer's entry in GenM id 0's drummerModelTrackStates (keyed by its track record's
//! UUID, payload 24) goes. Selection also sets the record's byte @0x2B bit 0x40 (N03).

fn tag(c: &[u8]) -> [u8; 4] {
    [c[3], c[2], c[1], c[0]]
}

fn is(c: &[u8], t: &str) -> bool {
    tag(c) == t.as_bytes()[..4]
}

fn id(c: &[u8]) -> u32 {
    u32::from_le_bytes(c[8..12].try_into().unwrap())
}

fn rd16(b: &[u8], o: usize) -> u16 {
    u16::from_le_bytes([b[o], b[o + 1]])
}

fn rd32(b: &[u8], o: usize) -> u32 {
    u32::from_le_bytes(b[o..o + 4].try_into().unwrap())
}

fn wr16(b: &mut [u8], o: usize, v: u16) {
    b[o..o + 2].copy_from_slice(&v.to_le_bytes());
}

fn wr32(b: &mut [u8], o: usize, v: u32) {
    b[o..o + 4].copy_from_slice(&v.to_le_bytes());
}

fn fix_len(c: &mut [u8]) {
    let n = (c.len() - 36) as u64;
    c[28..36].copy_from_slice(&n.to_le_bytes());
}

fn undo(c: &[u8]) -> bool {
    is(c, "USEl") || is(c, "UStk")
}

/// The record chunks (Trak with a payload) of a list sequence, in file order.
fn records(cs: &[Vec<u8>], list: u32) -> Vec<usize> {
    (0..cs.len()).filter(|&i| is(&cs[i], "Trak") && id(&cs[i]) == list && cs[i].len() >= 36 + 12 && !undo(&cs[i])).collect()
}

/// The tail Logic gives an unused strip (after its first 0xA7 bytes; N72, N03).
fn unused_tail() -> Vec<u8> {
    let mut t = vec![0u8; 201 - (0xA7 - 36)];
    let at = |o: usize| o - 0xA7;
    t[at(0xBC)] = 0xFF;
    t[at(0xCD)] = 0xEE;
    t[at(0xD3)] = 0x80;
    t[at(0xD5)] = 0x80;
    t[at(0xD6)] = 0x0C;
    t
}

/// A used strip (AuCO chunk) made unused as Logic does when its track goes.
pub fn emptied_strip(raw: &[u8]) -> Option<Vec<u8>> {
    if raw.len() < 0xA7 {
        return None;
    }
    let mut c = raw[..0xA7].to_vec();
    c[0x3C..0x3F].fill(0);
    c[0x72] &= !0x04;
    c[0x74] = 0;
    c[0x7A] = 0;
    c[0x94] = 0;
    c[0x95] = 0x10;
    c[0x9F] = 1;
    c.extend(unused_tail());
    fix_len(&mut c);
    Some(c)
}

/// The track with this channel (its Envi id >> 16) deleted.
pub fn delete_track(data: &[u8], channel: u32) -> Result<Vec<u8>, String> {
    let walked = crate::chunks::walk(data).map_err(|e| format!("{e:?}"))?;
    let live: Vec<&crate::chunks::Chunk> = walked.iter().filter(|c| crate::writeback::not_undo(c)).collect();
    let uuid = crate::mixer::track_strip_uuids(&live).get(&channel).copied().ok_or("its channel strip isn't found")?;
    let rows = crate::project::track_rows(&live);
    let row = rows.iter().find(|r| r.channel == channel).map(|r| r.row).ok_or("it isn't in the track list")?;
    let p = crate::project::read_project_data(data).map_err(|e| format!("{e:?}"))?;
    let t = p.tracks.iter().find(|t| t.channel == channel).ok_or("no such track")?;
    if t.regions.iter().any(|r| r.audio.is_some()) {
        return Err("it has audio regions (deleting those isn't decoded yet)".into());
    }
    let seqs: Vec<u32> = t.regions.iter().filter_map(|r| r.source.and_then(|s| s.seq)).collect();
    if seqs.len() != t.regions.len() {
        return Err("a region without its own sequence".into());
    }
    let mut cs: Vec<Vec<u8>> = walked.iter().map(|c| c.raw.to_vec()).collect();

    // --- its MIDI regions (N03): placements in the top folder, sequences, generator mementos ---
    let shared = |seq: u32| p.tracks.iter().filter(|o| o.channel != channel).flat_map(|o| o.regions.iter()).any(|r| r.source.and_then(|s| s.seq) == Some(seq));
    let mut below: Vec<(u32, u32)> = Vec::new();
    if let Some(ev) = cs.iter_mut().find(|c| is(c, "EvSq") && id(c) == 0x4_0000 && rd16(c, 6) == 23 && !undo(c)) {
        let mut out = ev[..36].to_vec();
        let mut o = 36;
        while o + 16 <= ev.len() {
            if ev[o] == 0x20 && o + 80 <= ev.len() {
                let seq = rd32(ev, o + 32) << 16;
                if seqs.contains(&seq) {
                    o += 80;
                    continue;
                }
                let mut rec = ev[o..o + 80].to_vec();
                let r = rd16(&rec, 20) as u32;
                if r > row + 1 {
                    wr16(&mut rec, 20, (r - 1) as u16);
                    below.push((seq, r - 1));
                }
                out.extend(rec);
                o += 80;
            } else {
                out.extend(&ev[o..o + 16]);
                o += 16;
            }
        }
        out.extend(&ev[o..]);
        fix_len(&mut out);
        *ev = out;
    }
    for (seq, r) in below {
        if let Some(m) = cs.iter_mut().find(|c| is(c, "MSeq") && id(c) == seq && !undo(c)) {
            let n = rd16(m, 36 + 16) as usize;
            let o = 36 + 18 + n + (n & 1) + 212;
            if o + 2 <= m.len() {
                wr16(m, o, (r as i16).wrapping_neg() as u16);
            }
        }
    }
    for &seq in &seqs {
        if shared(seq) {
            continue;
        }
        cs.retain(|c| undo(c) || !((is(c, "MSeq") || is(c, "Trak") || is(c, "EvSq")) && id(c) == seq) && !(is(c, "GenM") && c.len() > 36 + 16 && c[36 + 8] == 0x17 && rd32(c, 36 + 12) == seq >> 16));
    }

    // --- the strip and its units --------------------------------------------------------------
    let s = (0..cs.len()).find(|&i| is(&cs[i], "AuCO") && crate::mixer::uuid_after_marker(&cs[i]).is_some_and(|x| x.1 == uuid)).ok_or("no strip with its UUID")?;
    cs[s] = emptied_strip(&cs[s]).ok_or("the strip is too short")?;
    while cs.get(s + 1).is_some_and(|c| is(c, "AuCU")) {
        cs.remove(s + 1);
    }

    // --- the track list -----------------------------------------------------------------------
    let tl = records(&cs, 0x4_0000);
    let mine = *tl.iter().find(|&&i| rd32(&cs[i], 36 + 8) == channel).ok_or("no track record")?;
    let was_selected = rd16(&cs[mine], 36 + 2) & 1 != 0;
    let track_uuid: [u8; 16] = cs[mine][36 + 24..36 + 40].try_into().unwrap();
    let order: Vec<u32> = tl.iter().map(|&i| rd32(&cs[i], 36 + 8)).collect();
    let k = order.iter().position(|&c| c == channel).unwrap();
    let pick = if k > 0 { Some(order[k - 1]) } else { order.get(k + 1).copied() };
    cs.remove(mine);
    for (n, &i) in records(&cs, 0x4_0000).iter().enumerate() {
        wr32(&mut cs[i], 18, n as u32);
        if was_selected && Some(rd32(&cs[i], 36 + 8)) == pick {
            cs[i][36 + 2] |= 1;
            cs[i][36 + 0x28] |= 0x20;
            cs[i][36 + 0x2B] |= 0x40;
        }
    }
    if let Some(m) = cs.iter_mut().find(|c| is(c, "MSeq") && id(c) == 0x4_0000 && rd16(c, 6) == 23 && !undo(c)) {
        let n = rd16(m, 36 + 16) as usize;
        let o = 36 + 18 + n + (n & 1) + 10;
        if o + 4 <= m.len() {
            let v = rd32(m, o).saturating_sub(60);
            wr32(m, o, v);
        }
    }

    // --- the channel list and the automation folder -------------------------------------------
    let cl = records(&cs, 0x8_0000);
    if let Some(&mine) = cl.iter().find(|&&i| rd32(&cs[i], 36 + 8) == channel) {
        let rec = cs.remove(mine);
        cs.insert(cl[0], rec);
    }
    let cl = records(&cs, 0x8_0000);
    let mut row_of = std::collections::HashMap::new();
    for (n, &i) in cl.iter().enumerate() {
        wr32(&mut cs[i], 18, n as u32);
        row_of.insert(rd32(&cs[i], 36 + 8), n as u32 + 1);
    }
    let mut auto_rows = Vec::new();
    if let Some(ev) = cs.iter_mut().find(|c| is(c, "EvSq") && id(c) == 0x8_0000 && !undo(c)) {
        let mut o = 36;
        while o + 80 <= ev.len() && ev[o] == 0x20 {
            let ch = rd32(ev, o + 16);
            if let Some(&r) = row_of.get(&ch) {
                wr16(ev, o + 20, r as u16);
                auto_rows.push((rd32(ev, o + 32) << 16, r));
            }
            o += 80;
        }
    }
    for (seq, r) in auto_rows {
        if let Some(m) = cs.iter_mut().find(|c| is(c, "MSeq") && id(c) == seq && !undo(c)) {
            let n = rd16(m, 36 + 16) as usize;
            let o = 36 + 18 + n + (n & 1) + 212;
            if o + 2 <= m.len() {
                wr16(m, o, (r as i16).wrapping_neg() as u16);
            }
        }
    }

    // --- the mixer object ---------------------------------------------------------------------
    let e = (0..cs.len()).rev().find(|&i| is(&cs[i], "Envi") && id(&cs[i]) >> 16 == channel && !undo(&cs[i])).ok_or("no Envi")?;
    let x = rd16(&cs[e], 0x76);
    cs.remove(e);
    for c in cs.iter_mut().filter(|c| is(c, "Envi") && c.len() > 0x78 && c[0x75] == 0x11 && !undo(c)) {
        let cx = rd16(c, 0x76);
        if cx > x {
            wr16(c, 0x76, cx - 64);
        }
    }
    if was_selected {
        if let Some(pc) = pick {
            if let Some(c) = cs.iter_mut().rev().find(|c| is(c, "Envi") && id(c) >> 16 == pc && !undo(c)) {
                c[0x74] = 1;
            }
            // (1-based)
            let prow = rows.iter().find(|r| r.channel == pc).map_or(1, |r| if r.row > row { r.row } else { r.row + 1 });
            if let Some(song) = cs.iter_mut().find(|c| is(c, "Song")) {
                wr16(song, 0xF6, prow as u16);
                wr32(song, 0xFA, prow);
                wr32(song, 0x82, pc);
            }
        }
    }

    // --- a Drummer's state in GenM id 0 (keyed by its track record's UUID, N03) -------------
    let key = format!("\"{}\":{{", uuid::Uuid::from_bytes(track_uuid).hyphenated().to_string().to_uppercase());
    if let Some(g) = cs.iter_mut().find(|c| is(c, "GenM") && id(c) == 0 && !undo(c)) {
        if let Some(text) = std::str::from_utf8(&g[36 + 0x24..]).ok().map(str::to_string) {
            if let Some(a) = text.find(&key) {
                // the entry to its closing brace, with the comma before or after it
                let mut depth = 0;
                let mut end = a + key.len() - 1;
                for (k, ch) in text[end..].char_indices() {
                    match ch {
                        '{' => depth += 1,
                        '}' => {
                            depth -= 1;
                            if depth == 0 {
                                end += k + 1;
                                break;
                            }
                        }
                        _ => {}
                    }
                }
                let (mut a, mut end) = (a, end);
                if text[end..].starts_with(',') {
                    end += 1;
                } else if text[..a].ends_with(',') {
                    a -= 1;
                }
                let new = format!("{}{}", &text[..a], &text[end..]);
                let mut pl = g[36..36 + 0x24].to_vec();
                pl.extend(new.as_bytes());
                let n = pl.len() as u32;
                wr32(&mut pl, 0, n);
                wr32(&mut pl, 0x1C, new.len() as u32);
                g.truncate(36);
                g.extend(pl);
                fix_len(g);
            }
        }
    }

    // --- the patch's GenM ---------------------------------------------------------------------
    cs.retain(|c| !(is(c, "GenM") && !undo(c) && c.len() >= 36 + 16 && rd32(c, 36 + 12) == channel));

    let body = cs.concat();
    let mut out = data[..24].to_vec();
    out[0x10..0x14].copy_from_slice(&(body.len() as u32).to_le_bytes());
    out.extend(body);
    Ok(out)
}
