//! A GarageBand project's Logic model made into a Logic project's ProjectData, as Logic's own
//! conversion leaves it (Logic opens a .band with that conversion; a .logicx holding the model
//! unchanged is read as a Logic project and shows GarageBand's own state as Logic's).
//!
//! From Logic 13.0's conversions of five GarageBand for iOS songs (2.0, 2.2 and 2.3 models),
//! byte for byte against the model, and Logic opening Studio's saves (roundtrip RESULTS-SONGS,
//! -v2):
//!
//! - Track list (Trak records of MSeq 0x40000): payload byte 3 bit 0x04 is Logic's Hide flag
//!   (bit 0x01 mute, cleared where the strip is muted too, as Logic's conversion leaves it);
//!   GarageBand sets it on tracks it shows: cleared. GarageBand's type 4
//!   records are Logic's type 1. A record's u32 @4 names GarageBand's text sequence with the
//!   track's name; Logic's conversion moves the name to the channel object and clears it.
//! - GarageBand ends the list with type 1 rows on its Aux 1 and Stereo Out channels. Logic's
//!   conversion removes the aux row and its channel object (the strip no longer in use, its
//!   channel list record first, as deltrack.rs) and makes the output row the list's closing
//!   type 3 record (0x10 @0x2E; 10 07 @0x32 where empty), master FX regions and all.
//! - Channel objects (Envi): the name at payload 158 is padded to an even length and the strip
//!   link (the strip's AuCO channel + 1, u16) follows it, so a rename changing the parity must
//!   move the pad (unpadded, Logic loses the strip: no Mixer strip, its mute gone). Default
//!   "Inst 12" / "Audio 3" names become the track's; GarageBand's aux buses "Bus 1" / "Bus 2"
//!   Logic's "Echo" / "Reverb"; "No Output" "Not Assigned"; GarageBand's 0x08 @0x9A cleared
//!   with bit 0 @0x2D set; GarageBand for iOS 2.0's object class @0x9B 0x18 lower (its
//!   Drummer's 0x04 Logic's 0x4C); the output's class the Master's (0x14).
//! - GarageBand for iOS 2.3's master FX region automation (0x50 records with byte 1 0x40 and
//!   continuation units) is what made Logic 13 ask "Automation Data Converted": Logic's form
//!   is one 0x51 record per point (parameter 0x128 -> 0x7EA, the on/off 0x129 -> 0x7EB, 0/1),
//!   each lane starting at the region's start; their lane settings (AuEv) mode 8 becomes 0x0A.

use crate::chunks;

fn is(c: &[u8], t: &str) -> bool {
    c.len() >= 36 && [c[3], c[2], c[1], c[0]] == t.as_bytes()[..4]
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

/// The track list's records (Trak of MSeq 0x40000 with a payload), in file order.
fn rows(cs: &[Vec<u8>]) -> Vec<usize> {
    (0..cs.len()).filter(|&i| is(&cs[i], "Trak") && id(&cs[i]) == 0x4_0000 && cs[i].len() >= 36 + 15 && !undo(&cs[i])).collect()
}

/// What a channel object stands for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Bus {
    Aux,
    Output,
}

/// GarageBand's default channel name ("Inst 12", "Audio 3"), which its tracks don't show.
fn default_name(n: &str) -> bool {
    let Some((a, b)) = n.rsplit_once(' ') else { return false };
    matches!(a, "Inst" | "Audio") && !b.is_empty() && b.bytes().all(|c| c.is_ascii_digit())
}

/// The name Logic gives a track: its record's text sequence (payload u32 @4 = the TxSq's id
/// >> 16), a NUL-ended name at payload 98 there (every track of a GarageBand for iOS 2.2 song
/// read as Logic 13 lists it).
fn track_name(cs: &[Vec<u8>], record: &[u8]) -> Option<String> {
    let tx = rd32(record, 36 + 4);
    if tx == 0 {
        return None;
    }
    let c = cs.iter().rev().find(|c| is(c, "TxSq") && !undo(c) && id(c) >> 16 == tx)?;
    let t = c.get(36 + 98..)?;
    let end = t.iter().position(|b| *b == 0)?;
    std::str::from_utf8(&t[..end]).ok().filter(|n| !n.trim().is_empty()).map(str::to_string)
}

/// A channel object's name (payload 158: u16 length, the text, a pad byte when the length is
/// odd: the strip link and the rest follow at an even offset) set to `name`.
pub fn set_envi_name(payload: &[u8], name: &str) -> Option<Vec<u8>> {
    let n = u16::from_le_bytes(payload.get(158..160)?.try_into().ok()?) as usize;
    let end = 160 + n + (n & 1);
    payload.get(..end)?;
    let mut out = payload[..158].to_vec();
    out.extend_from_slice(&(name.len() as u16).to_le_bytes());
    out.extend_from_slice(name.as_bytes());
    if name.len() & 1 == 1 {
        out.push(0);
    }
    out.extend_from_slice(&payload[end..]);
    Some(out)
}

/// The channel strip a channel object plays through: the u16 after its padded name, the
/// strip's channel (AuCO header u32 @12 >> 16) + 1; 0 for none.
fn strip_link(payload: &[u8]) -> Option<u32> {
    let n = u16::from_le_bytes(payload.get(158..160)?.try_into().ok()?) as usize;
    let o = 160 + n + (n & 1);
    Some(u16::from_le_bytes(payload.get(o..o + 2)?.try_into().ok()?) as u32).filter(|l| *l > 0 && *l < 0x4000)
}

/// What the conversion changed.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Report {
    /// Track rows whose Hide flag was cleared (rows from 0, as read).
    pub shown: Vec<u32>,
    /// Aux rows removed with their channel objects (the channel objects).
    pub aux_rows: Vec<u32>,
    /// The output row made the list's closing record (its channel object).
    pub output_row: Option<u32>,
    /// Channel objects renamed: (channel, old name, new name).
    pub renamed: Vec<(u32, String, String)>,
    /// GarageBand automation lane settings put in Logic's form.
    pub lane_settings: usize,
    /// GarageBand region automation events put in Logic's form.
    pub region_events: usize,
    /// Strips whose plug-ins were moved into consecutive slots.
    pub slots_compacted: usize,
    /// What isn't converted.
    pub left: Vec<String>,
}

/// GarageBand's region automation parameters (master FX) as Logic's conversion numbers them,
/// and whether the value is an on/off (GarageBand 0/127, Logic 0/1).
fn fx_param(p: u16) -> Option<(u16, bool)> {
    match p {
        0x128 => Some((0x7EA, false)),
        0x129 => Some((0x7EB, true)),
        _ => None,
    }
}

/// A sequence's events with GarageBand's region automation (a 0x50 record with byte 1 0x40,
/// its continuation units up to the one whose byte 7 is 0xA4) as Logic's: one 16-byte 0x51
/// record each (position, value @11, parameter @12), the lanes starting at the region's start
/// with their first value, by position. None: nothing to convert, or a parameter not known.
fn region_automation(pl: &[u8]) -> Option<(Vec<u8>, usize)> {
    if pl.len() % 16 != 0 || !pl.chunks(16).any(|u| u[0] == 0x50 && u[1] == 0x40) {
        return None;
    }
    let units: Vec<&[u8]> = pl.chunks(16).collect();
    let mut head: Vec<u8> = Vec::new();
    let mut events: Vec<[u8; 16]> = Vec::new();
    let mut tail: Vec<u8> = Vec::new();
    let mut k = 0;
    while k < units.len() {
        let u = units[k];
        if u[0] == 0x50 && u[1] == 0x40 {
            let end = (k + 1..units.len().min(k + 9)).find(|&j| units[j][7] == 0xA4)?;
            let (param, onoff) = fx_param(u16::from_le_bytes([u[12], u[13]]))?;
            let mut e = [0u8; 16];
            e[0] = 0x51;
            e[2..8].copy_from_slice(&u[2..8]);
            e[11] = if onoff { (u[11] != 0) as u8 } else { u[11] };
            e[12..14].copy_from_slice(&param.to_le_bytes());
            events.push(e);
            k = end + 1;
        } else if events.is_empty() {
            head.extend_from_slice(u);
            k += 1;
        } else {
            tail.extend(units[k..].concat());
            break;
        }
    }
    if tail.chunks(16).any(|u| u[0] == 0x50 && u[1] == 0x40) {
        return None;
    }
    let n = events.len();
    // (the region's start: its first record's position, a 0x32 one)
    let start = (head.len() >= 8).then(|| rd32(&head, 4));
    if let Some(start) = start {
        let mut params: Vec<u16> = events.iter().map(|e| u16::from_le_bytes([e[12], e[13]])).collect();
        params.dedup();
        params.sort_unstable();
        params.dedup();
        for p in params {
            let first = events.iter().filter(|e| u16::from_le_bytes([e[12], e[13]]) == p).min_by_key(|e| rd32(&e[..], 4)).copied();
            if let Some(f) = first.filter(|f| rd32(&f[..], 4) > start) {
                let mut e = [0u8; 16];
                e[0] = 0x51;
                e[4..8].copy_from_slice(&start.to_le_bytes());
                e[11] = f[11];
                e[12..14].copy_from_slice(&p.to_le_bytes());
                events.push(e);
            }
        }
    }
    events.sort_by_key(|e| (rd32(&e[..], 4), u16::from_le_bytes([e[12], e[13]])));
    let mut out = head;
    for e in &events {
        out.extend_from_slice(e);
    }
    out.extend(tail);
    Some((out, n))
}

/// The model `data` (a GarageBand projectData's Logic song) as Logic's conversion makes it.
pub fn for_logic(data: &[u8]) -> Result<(Vec<u8>, Report), String> {
    let walked = chunks::walk(data).map_err(|e| e.to_string())?;
    // (each track's strip as the reader finds it, by channel object: its kind and channel)
    let read = crate::project::read_project_data(data).map_err(|e| format!("{e:?}"))?;
    let strip: std::collections::HashMap<u32, (crate::mixer::StripKind, u32)> = read
        .tracks
        .iter()
        .enumerate()
        .filter_map(|(k, t)| {
            let s = read.mixer.strips.get(read.mixer.track_strip.get(k).copied().flatten()?)?;
            Some((t.channel, (s.kind, s.channel)))
        })
        .collect();
    let mut cs: Vec<Vec<u8>> = walked.iter().map(|c| c.raw.to_vec()).collect();
    let mut rep = Report::default();
    let envi_at = |cs: &[Vec<u8>], ch: u32| (0..cs.len()).rev().find(|&i| is(&cs[i], "Envi") && !undo(&cs[i]) && id(&cs[i]) >> 16 == ch && cs[i].len() > 36 + 160);
    let name_of = |c: &[u8]| -> Option<String> {
        let n = rd16(c, 36 + 158) as usize;
        c.get(36 + 160..36 + 160 + n).map(|b| String::from_utf8_lossy(b).into_owned())
    };
    let bus_of = |cs: &[Vec<u8>], ch: u32| -> Option<Bus> {
        use crate::mixer::StripKind;
        match strip.get(&ch).map(|s| s.0) {
            Some(StripKind::Aux) => return Some(Bus::Aux),
            Some(StripKind::Output | StripKind::Master) => return Some(Bus::Output),
            Some(StripKind::Instrument | StripKind::Audio) => return None,
            _ => {}
        }
        let n = envi_at(cs, ch).and_then(|e| name_of(&cs[e]))?;
        if n.starts_with("Aux ") {
            Some(Bus::Aux)
        } else if n == "Stereo Out" || n == "Master" || n.starts_with("Output") {
            Some(Bus::Output)
        } else {
            None
        }
    };
    let rename = |cs: &mut Vec<Vec<u8>>, rep: &mut Report, e: usize, name: &str| {
        let Some(old) = name_of(&cs[e]) else { return };
        if old == name {
            return;
        }
        if let Some(pl) = set_envi_name(&cs[e][36..], name) {
            let ch = id(&cs[e]) >> 16;
            cs[e].truncate(36);
            cs[e].extend(pl);
            fix_len(&mut cs[e]);
            rep.renamed.push((ch, old, name.to_string()));
        }
    };

    // --- 1. hidden tracks shown; GarageBand's type 4 records Logic's type 1 --------------------
    for i in rows(&cs) {
        let c = &mut cs[i];
        // (a Drummer's or Live Loops track's record starts with 4 or 10: the same flag)
        if matches!(c[36], 1 | 4 | 10) && c[36 + 3] & 0x04 != 0 {
            c[36 + 3] &= !0x04;
            rep.shown.push(rd32(c, 18));
        }
        if c[36] == 4 {
            c[36] = 1;
        }
    }

    // --- 2. channel objects named as their tracks (the record's text sequence, then none) ----
    for i in rows(&cs) {
        if !matches!(cs[i][36], 1 | 10) {
            continue;
        }
        let ch = rd32(&cs[i], 36 + 8);
        // (a muted track's strip is muted too: Logic's conversion keeps the strip's mute only)
        if cs[i][36 + 3] & 0x01 != 0 {
            let link = envi_at(&cs, ch).and_then(|e| strip_link(&cs[e][36..]));
            if link.is_some_and(|l| cs.iter().any(|c| is(c, "AuCO") && !undo(c) && c.len() > 0x7E && rd32(c, 12) >> 16 == l - 1 && c[0x7E] & 1 != 0)) {
                cs[i][36 + 3] &= !0x01;
            }
        }
        let Some(name) = track_name(&cs, &cs[i]) else { continue };
        if let Some(e) = envi_at(&cs, ch) {
            // (a name given in Studio stays: only GarageBand's own "Inst 12" goes)
            if name_of(&cs[e]).is_some_and(|n| default_name(&n)) {
                rename(&mut cs, &mut rep, e, &name);
            }
            wr32(&mut cs[i], 36 + 4, 0);
        }
    }

    // --- 3. GarageBand's aux and output rows ---------------------------------------------------
    // (rows that hold placements stay: the top folder's records (EvSq 0x40000, 0x20, 80 bytes)
    // name their row, from 1, @20)
    let top = (0..cs.len()).find(|&i| is(&cs[i], "EvSq") && id(&cs[i]) == 0x4_0000 && rd16(&cs[i], 6) == 23 && !undo(&cs[i]));
    let placed_rows: Vec<u32> = top
        .map(|t| {
            let ev = &cs[t];
            let mut v = Vec::new();
            let mut o = 36;
            while o + 16 <= ev.len() {
                if ev[o] == 0x20 && o + 80 <= ev.len() {
                    v.push(rd16(ev, o + 20) as u32);
                    o += 80;
                } else {
                    o += 16;
                }
            }
            v
        })
        .unwrap_or_default();
    let has_closing = rows(&cs).iter().any(|&i| cs[i][36] == 3);
    let list = rows(&cs);
    let mut drop = Vec::new();
    for (k, &i) in list.iter().enumerate() {
        let c = &cs[i];
        // (a stack's subtrack (depth @14) is a track of its own)
        if c[36] != 1 || c[36 + 14] != 0 {
            continue;
        }
        let ch = rd32(c, 36 + 8);
        let row = rd32(c, 18);
        match bus_of(&cs, ch) {
            Some(Bus::Aux) if !placed_rows.contains(&(row + 1)) => drop.push(i),
            // (the output row: Logic's closing record, its master FX regions on it too)
            Some(Bus::Output) if !has_closing && rep.output_row.is_none() && list[k + 1..].iter().all(|j| bus_of(&cs, rd32(&cs[*j], 36 + 8)) == Some(Bus::Aux)) => {
                let c = &mut cs[i];
                c[36] = 3;
                // (as Logic's: 0x10 @0x2E; GarageBand for iOS 2.2's empty @0x32 10 07)
                if let Some(b) = c.get_mut(36 + 0x2E) {
                    *b = 0x10;
                }
                if c.get(36 + 0x32..36 + 0x34) == Some(&[0, 0]) {
                    c[36 + 0x32] = 0x10;
                    c[36 + 0x33] = 0x07;
                }
                // (a version 6 record's last byte: 0 on Logic's closing record; GarageBand's 0xFF
                // there kept Logic 13 from showing the output track)
                if c.len() > 36 + 0x38 {
                    c[36 + 0x38] = 0;
                }
                rep.output_row = Some(ch);
            }
            _ => {}
        }
    }
    if !drop.is_empty() {
        let gone: Vec<u32> = drop.iter().map(|&i| rd32(&cs[i], 18)).collect();
        rep.aux_rows = drop.iter().map(|&i| rd32(&cs[i], 36 + 8)).collect();
        // (placements on rows below a removed one move up, with their MSeq's -row 212 bytes
        // after its name, deltrack.rs)
        let shift = |r: u32| gone.iter().filter(|g| **g + 1 < r).count() as u32;
        let mut moved: Vec<(u32, u32)> = Vec::new();
        if let Some(t) = top {
            let ev = &mut cs[t];
            let mut o = 36;
            while o + 16 <= ev.len() {
                if ev[o] == 0x20 && o + 80 <= ev.len() {
                    let r = rd16(ev, o + 20) as u32;
                    let s = shift(r);
                    if s > 0 {
                        wr16(ev, o + 20, (r - s) as u16);
                        moved.push((rd32(ev, o + 32) << 16, r - s));
                    }
                    o += 80;
                } else {
                    o += 16;
                }
            }
        }
        for (seq, r) in moved {
            set_mseq_row(&mut cs, seq, r);
        }
        let n_drop = drop.len() as u32;
        for i in drop.into_iter().rev() {
            cs.remove(i);
        }
        for (n, i) in rows(&cs).into_iter().enumerate() {
            wr32(&mut cs[i], 18, n as u32);
        }
        if let Some(m) = cs.iter_mut().find(|c| is(c, "MSeq") && id(c) == 0x4_0000 && rd16(c, 6) == 23 && !undo(c)) {
            let n = rd16(m, 36 + 16) as usize;
            let o = 36 + 18 + n + (n & 1) + 10;
            if o + 4 <= m.len() {
                let v = rd32(m, o).saturating_sub(60 * n_drop);
                wr32(m, o, v);
            }
        }
        // the aux channel objects go as Logic deletes a track's (deltrack.rs): the strip no
        // longer in use, the object removed, its channel list record first
        for &ch in &rep.aux_rows {
            if let Some(e) = envi_at(&cs, ch) {
                if let Some(link) = strip_link(&cs[e][36..]) {
                    if let Some(s) = cs.iter_mut().find(|c| is(c, "AuCO") && !undo(c) && c.len() > 0x7A && rd32(c, 12) >> 16 == link - 1) {
                        s[0x7A] = 0;
                    }
                }
            }
            cs.retain(|c| undo(c) || !(is(c, "Envi") && id(c) >> 16 == ch));
            let cl: Vec<usize> = (0..cs.len()).filter(|&i| is(&cs[i], "Trak") && id(&cs[i]) == 0x8_0000 && cs[i].len() >= 36 + 12 && !undo(&cs[i])).collect();
            if let Some(&mine) = cl.iter().find(|&&i| rd32(&cs[i], 36 + 8) == ch) {
                let rec = cs.remove(mine);
                cs.insert(cl[0], rec);
            }
        }
        let cl: Vec<usize> = (0..cs.len()).filter(|&i| is(&cs[i], "Trak") && id(&cs[i]) == 0x8_0000 && cs[i].len() >= 36 + 12 && !undo(&cs[i])).collect();
        let mut row_of = std::collections::HashMap::new();
        for (n, &i) in cl.iter().enumerate() {
            wr32(&mut cs[i], 18, n as u32);
            row_of.insert(rd32(&cs[i], 36 + 8), n as u32 + 1);
        }
        let mut auto_rows = Vec::new();
        if let Some(ev) = cs.iter_mut().find(|c| is(c, "EvSq") && id(c) == 0x8_0000 && !undo(c)) {
            let mut o = 36;
            while o + 80 <= ev.len() && ev[o] == 0x20 {
                if let Some(&r) = row_of.get(&rd32(ev, o + 16)) {
                    wr16(ev, o + 20, r as u16);
                    auto_rows.push((rd32(ev, o + 32) << 16, r));
                }
                o += 80;
            }
        }
        for (seq, r) in auto_rows {
            set_mseq_row(&mut cs, seq, r);
        }
    }

    // --- 4. channel objects: the buses named after their effect, Logic's flags ----------------
    let units = |cs: &[Vec<u8>], strip: u32| -> Vec<String> {
        cs.iter()
            .filter(|c| is(c, "AuCU") && !undo(c) && c.len() != 112 && rd32(c, 12) >> 16 == strip)
            .filter_map(|c| {
                let t = c.get(36 + 0x78..36 + 0x98)?;
                let end = t.iter().position(|b| *b == 0)?;
                std::str::from_utf8(&t[..end]).ok().filter(|n| n.len() > 1 && n.bytes().all(|b| (0x20..0x7F).contains(&b))).map(str::to_string)
            })
            .collect()
    };
    let buses: Vec<usize> = (0..cs.len()).filter(|&i| is(&cs[i], "Envi") && !undo(&cs[i]) && cs[i].len() > 36 + 160 && name_of(&cs[i]).is_some_and(|n| n.strip_prefix("Bus ").is_some_and(|d| !d.is_empty() && d.bytes().all(|b| b.is_ascii_digit())))).collect();
    for e in buses {
        // (its strip's one effect; else GarageBand's two sends: Bus 1 Echo, Bus 2 Reverb, as
        // Logic's conversion names them when the strip holds none)
        let fx = match strip_link(&cs[e][36..]).map(|l| units(&cs, l - 1)).as_deref() {
            Some([fx]) => Some(fx.clone()),
            _ => match name_of(&cs[e]).as_deref() {
                Some("Bus 1") => Some("Echo".to_string()),
                Some("Bus 2") => Some("Reverb".to_string()),
                _ => None,
            },
        };
        if let Some(fx) = fx {
            rename(&mut cs, &mut rep, e, &fx);
        }
    }
    // (GarageBand for iOS 2.0 (0x06EB) numbers the objects' class @0x9B 0x18 higher than
    // Logic, its Drummer 0x04 where Logic has 0x4C)
    // (only on the model as GarageBand wrote it: its output row not Logic's closing record yet)
    let old_classes = rd16(data, 4) < 0x07D0 && rep.output_row.is_some();
    for c in cs.iter_mut().filter(|c| is(c, "Envi") && c.len() > 36 + 0x9C) {
        if undo(c) || id(c) == 0 {
            continue;
        }
        if old_classes {
            let k = &mut c[36 + 0x9B];
            *k = match *k {
                0x04 => 0x4C,
                k @ 0x18..=0x3F => k - 0x18,
                k => k,
            };
        }
        // (the output's class as Logic's conversion leaves it, the Master's)
        if rep.output_row == Some(id(c) >> 16) && c[36 + 0x9B] == 0x18 {
            c[36 + 0x9B] = 0x14;
        }
        // (GarageBand's objects have 0x08 @0x9A, Logic's none; Logic's conversion clears it
        // and sets bit 0 @0x2D on every one)
        if c[36 + 0x9A] == 0x08 {
            c[36 + 0x2D] |= 0x01;
            c[36 + 0x9A] = 0;
        }
    }

    if let Some(e) = envi_at(&cs, 0).filter(|&e| name_of(&cs[e]).as_deref() == Some("No Output")) {
        rename(&mut cs, &mut rep, e, "Not Assigned");
    }

    // --- 5. GarageBand's region automation and lane settings ----------------------------------
    for c in cs.iter_mut().filter(|c| is(c, "EvSq")) {
        if undo(c) {
            continue;
        }
        if c[36..].chunks(16).any(|u| u.len() == 16 && u[0] == 0x50 && u[1] == 0x40) {
            match region_automation(&c[36..]) {
                Some((pl, n)) => {
                    c.truncate(36);
                    c.extend(pl);
                    fix_len(c);
                    rep.region_events += n;
                }
                None => rep.left.push(format!("region automation in sequence {:#x}", id(c))),
            }
        }
    }
    for c in cs.iter_mut().filter(|c| is(c, "AuEv") && c.len() >= 36 + 0x34) {
        if rd32(c, 36 + 0x2C) != 8 {
            continue;
        }
        wr32(c, 36 + 0x2C, 0x0A);
        if rd32(c, 36) == 0x7FFF_FFFF {
            wr32(c, 36, 0x7F00_0000);
        }
        wr32(c, 36 + 0x0C, 0);
        wr32(c, 36 + 0x30, 0);
        rep.lane_settings += 1;
    }

    // --- 6. each strip's plug-ins in consecutive slots ----------------------------------------
    compact_slots(&mut cs, &mut rep);

    let body = cs.concat();
    let mut out = data[..24].to_vec();
    out[0x10..0x14].copy_from_slice(&(body.len() as u32).to_le_bytes());
    out.extend(body);
    Ok((out, rep))
}

/// GarageBand keeps each effect in its own fixed slot (Compressor 7, Track EQ 12 …), leaving
/// empty slots between them, in Logic 12's strip layout (AuCO @0x40 = 2: the first plug-in
/// slot, the instrument's; @0x42 = 11 insert slots; the channel strip setting and data units
/// from 2 + 11 + 3 = 16). Logic's conversion lays every strip out as Logic 13 does (@0x40 = 3;
/// @0x42 the project's insert slot count, its most effects on a strip + 1, at least 7; those
/// units from 3 + count + 3) with the plug-ins one under the other: an instrument strip's
/// instrument in 3 and its effects from 4, any other strip's effects from 3 (Logic shows
/// nothing for an output strip's effect in 2: GarageBand's Remix FX went missing, and with
/// it the Stereo Out track its FX regions automate). The plug-in units (payload u16 @4 = 1)
/// are numbered from 0 (payload u16 @6), GarageBand's own kind 3 unit (slot 15) is left out,
/// the slot table (a u32 per slot from 0xA8, @0x3E entries) follows, and the strip's flags
/// as Logic's conversion leaves them (@0x71 bit 0x08 off, @0x73 bit 0x40 on and 0x10 off; an
/// output's @0x70 bit 0x40, the Master's @0x72 bit 0x04). The track automation of a plug-in
/// whose number changed (kind 0x51 + its number) follows it. Studio reads either layout with
/// Logic 12's numbers (plugin.rs studio_slots).
fn compact_slots(cs: &mut Vec<Vec<u8>>, rep: &mut Report) {
    // (by strip channel (AuCO header u32 @12 >> 16): old number -> new)
    let mut moved: std::collections::HashMap<u32, Vec<(u16, u16)>> = std::collections::HashMap::new();
    let gb_strip = |c: &[u8]| is(c, "AuCO") && !undo(c) && c.len() > 0xC0 && c[0x40] == 2 && c[0x42] == 11;
    let plugin = |c: &[u8]| c.len() >= 36 + 8 && c[36 + 4] == 1 && c[36 + 5] == 0 && (2..16).contains(&(rd32(c, 16) >> 16));
    // (Logic's insert slot count is the project's: the most effects on a strip + 1, at least 7)
    let mut most = 0u32;
    let mut k = 0;
    while k < cs.len() {
        if gb_strip(&cs[k]) {
            let inst = cs[k][0x28] == 0x43;
            let mut n = 0u32;
            let mut j = k + 1;
            while j < cs.len() && is(&cs[j], "AuCU") {
                if plugin(&cs[j]) && !(inst && rd32(&cs[j], 16) >> 16 == 2) {
                    n += 1;
                }
                j += 1;
            }
            most = most.max(n);
            k = j;
        } else {
            k += 1;
        }
    }
    let count = 7u32.max(most + 1);
    // (GarageBand's own unit kind 3 (slot 15) Logic's conversion leaves out)
    let mut k = 0;
    let mut owner_gb = false;
    let mut keep = vec![true; cs.len()];
    while k < cs.len() {
        if is(&cs[k], "AuCO") {
            owner_gb = gb_strip(&cs[k]);
        } else if !is(&cs[k], "AuCU") {
            owner_gb = false;
        } else if owner_gb && cs[k].len() >= 36 + 8 && cs[k][36 + 4] == 3 && cs[k][36 + 5] == 0 {
            keep[k] = false;
        }
        k += 1;
    }
    if keep.iter().any(|k| !k) {
        let mut it = keep.iter();
        let mut v: Vec<Vec<u8>> = std::mem::take(cs);
        v.retain(|_| *it.next().unwrap());
        *cs = v;
    }
    let mut i = 0;
    while i < cs.len() {
        if !gb_strip(&cs[i]) {
            i += 1;
            continue;
        }
        let strip = i;
        let kind = cs[strip][0x28];
        let instrument = kind == 0x43;
        let mut units = Vec::new();
        let mut j = i + 1;
        while j < cs.len() && is(&cs[j], "AuCU") {
            units.push(j);
            j += 1;
        }
        i = j;
        let plugins: Vec<usize> = units.iter().copied().filter(|&u| plugin(&cs[u])).collect();
        // (the instrument, then the effects; Logic 13's 7 insert slots, more when needed)
        let first = if instrument && plugins.first().is_some_and(|&u| rd32(&cs[u], 16) >> 16 == 2) { 3 } else { 4 };
        let tail = 3 + count + 3;
        let mut plan: Vec<(usize, u32, u16)> = Vec::new();
        for (k, &u) in plugins.iter().enumerate() {
            let slot = if instrument { first + k as u32 } else { 3 + k as u32 };
            plan.push((u, slot, k as u16));
        }
        let n_old = cs[strip][0x3E] as usize;
        let mut table: Vec<(u32, u32)> = Vec::new();
        for &u in &units {
            let old = rd32(&cs[u], 16) >> 16;
            let new = match plan.iter().find(|p| p.0 == u) {
                Some(p) => p.1,
                None if old >= 16 => old - 16 + tail,
                None => old,
            };
            table.push((old, new));
        }
        let n_new = table.iter().map(|t| t.1 as usize + 1).max().unwrap_or(0).max(n_old.min(2));
        for (&u, &(_, new)) in units.iter().zip(&table) {
            let h = (rd32(&cs[u], 16) & 0xFFFF) | (new << 16);
            wr32(&mut cs[u], 16, h);
        }
        for &(u, _, no) in &plan {
            let old_no = rd16(&cs[u], 36 + 6);
            wr16(&mut cs[u], 36 + 6, no);
            if old_no != no {
                moved.entry(rd32(&cs[strip], 12) >> 16).or_default().push((old_no, no));
            }
        }
        // the slot table, as long as its last unit needs (shorter than GarageBand's)
        let mut c = cs[strip].clone();
        let entries: Vec<u32> = (0..n_new).map(|k| u32::from(table.iter().any(|t| t.1 as usize == k))).collect();
        let mut body = c[..0xA8].to_vec();
        for e in &entries {
            body.extend(e.to_le_bytes());
        }
        body.extend_from_slice(&c[0xA8 + 4 * n_old..]);
        c = body;
        c[0x3E] = n_new as u8;
        c[0x40] = 3;
        c[0x42] = count as u8;
        c[0x71] &= !0x08;
        c[0x73] = (c[0x73] | 0x40) & !0x10;
        if matches!(kind, 0x44 | 0x4C) {
            c[0x70] |= 0x40;
        }
        if kind == 0x46 {
            c[0x72] |= 0x04;
        }
        fix_len(&mut c);
        cs[strip] = c;
        rep.slots_compacted += 1;
    }
    if moved.is_empty() {
        return;
    }
    // the track automation folder's records (EvSq 0x80000: channel object @16, sequence @32)
    // by strip: the channel object's strip link
    let mut seqs: Vec<(u32, u32)> = Vec::new();
    if let Some(ev) = cs.iter().find(|c| is(c, "EvSq") && id(c) == 0x8_0000 && !undo(c)) {
        let mut o = 36;
        while o + 80 <= ev.len() && ev[o] == 0x20 {
            seqs.push((rd32(ev, o + 16), rd32(ev, o + 32) << 16));
            o += 80;
        }
    }
    for (obj, seq) in seqs {
        let Some(link) = cs.iter().rev().find(|c| is(c, "Envi") && !undo(c) && id(c) >> 16 == obj).and_then(|c| strip_link(&c[36..])) else { continue };
        let Some(map) = moved.get(&(link - 1)) else { continue };
        for c in cs.iter_mut().filter(|c| is(c, "EvSq") && id(c) == seq) {
            if undo(c) || (c.len() - 36) % 16 != 0 {
                continue;
            }
            let mut o = 36;
            while o + 16 <= c.len() {
                let k = c[o];
                if (0x51..=0x5F).contains(&k) {
                    if let Some(&(_, no)) = map.iter().find(|m| m.0 == u16::from(k - 0x51)) {
                        c[o] = 0x51 + no as u8;
                    }
                }
                o += 16;
            }
        }
    }
}

/// A sequence's MSeq row field (the i16 212 bytes after its name: -row, deltrack.rs).
fn set_mseq_row(cs: &mut [Vec<u8>], seq: u32, r: u32) {
    if let Some(m) = cs.iter_mut().find(|c| is(c, "MSeq") && id(c) == seq && !undo(c)) {
        let n = rd16(m, 36 + 16) as usize;
        let o = 36 + 18 + n + (n & 1) + 212;
        if o + 2 <= m.len() {
            wr16(m, o, (r as i16).wrapping_neg() as u16);
        }
    }
}

/// A GarageBand project (`p`, opened from a .band whose Logic model is `model`) saved as a new
/// Logic project at `dest`, as the app's Save As does (tests, examples): Save writes the
/// project into the model as it was read, then the bytes are converted.
pub fn save_new(p: &crate::Project, model: &[u8], dest: &std::path::Path, folder: bool) -> Result<(crate::save::Saved, Report), String> {
    let name = dest.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| "Untitled".into());
    let alt = crate::newproj::create_with_data(dest, &name, model, track_count(p), folder, p.sample_rate).map_err(|e| e.to_string())?;
    let mut q = p.clone();
    q.name = name;
    q.path = dest.to_path_buf();
    let mut saved = crate::save::save(&q, model).map_err(|e| format!("{e:?}"))?;
    let (data, rep) = for_logic(&saved.data)?;
    saved.data = data;
    std::fs::write(alt.join("ProjectData"), &saved.data).map_err(|e| e.to_string())?;
    crate::save::update_metadata(&alt, &q);
    Ok((saved, rep))
}

/// The project's tracks Logic shows (not GarageBand's bus rows, which Studio hides).
pub fn track_count(p: &crate::Project) -> usize {
    p.tracks.iter().filter(|t| !(t.extra.hidden && crate::project::bus_track(t))).count()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chunk(tag: &str, version: u16, index: u16, id: u32, payload: &[u8]) -> Vec<u8> {
        let t = tag.as_bytes();
        let mut c = vec![t[3], t[2], t[1], t[0]];
        c.extend(version.to_le_bytes());
        c.extend(index.to_le_bytes());
        c.extend(id.to_le_bytes());
        c.extend([0u8; 16]);
        c.extend((payload.len() as u64).to_le_bytes());
        c.extend(payload);
        c
    }

    fn file(cs: &[Vec<u8>]) -> Vec<u8> {
        let body = cs.concat();
        let mut f = chunks::MAGIC.to_vec();
        f.extend([0xD0, 0x07, 3, 0, 4, 0, 0, 0, 1, 0, 8, 0]);
        f.extend((body.len() as u32).to_le_bytes());
        f.extend([0u8; 4]);
        f.extend(body);
        f
    }

    /// A version 5 channel object named `name`.
    fn envi(ch: u32, name: &str) -> Vec<u8> {
        let mut pl = vec![0u8; 158];
        pl.extend((name.len() as u16).to_le_bytes());
        pl.extend(name.as_bytes());
        if name.len() & 1 == 1 {
            pl.push(0);
        }
        pl.resize(pl.len().max(452), 0);
        chunk("Envi", 5, 20, ch << 16, &pl)
    }

    /// A track list record (version 4): type, flags byte 3, text sequence, channel; row in the header.
    fn record(row: u32, kind: u8, flags: u8, tx: u32, ch: u32) -> Vec<u8> {
        let mut pl = vec![0u8; 56];
        pl[0] = kind;
        pl[3] = flags;
        pl[4..8].copy_from_slice(&tx.to_le_bytes());
        pl[8..12].copy_from_slice(&ch.to_le_bytes());
        let mut c = chunk("Trak", 4, 23, 0x4_0000, &pl);
        c[18..22].copy_from_slice(&row.to_le_bytes());
        c
    }

    fn txsq(tx: u32, name: &str) -> Vec<u8> {
        let mut pl = vec![0u8; 98];
        pl.extend(name.as_bytes());
        pl.extend([0, 0]);
        chunk("TxSq", 1, 32, tx << 16, &pl)
    }

    fn root(rows: u32) -> Vec<u8> {
        let name = b"Root Folder";
        let mut pl = vec![0u8; 16];
        pl.extend((name.len() as u16).to_le_bytes());
        pl.extend(name);
        pl.push(0);
        pl.extend([0u8; 10]);
        pl.extend((rows * 60).to_le_bytes());
        pl.resize(304, 0);
        chunk("MSeq", 2, 23, 0x4_0000, &pl)
    }

    fn auev(mode: u32) -> Vec<u8> {
        let mut pl = vec![0u8; 52];
        pl[0x2C..0x30].copy_from_slice(&mode.to_le_bytes());
        chunk("AuEv", 1, 0, 0xFFFF_0000, &pl)
    }

    /// GarageBand's shape: two tracks (the second hidden), then its Aux 1 and Stereo Out rows.
    fn garageband() -> Vec<u8> {
        file(&[
            envi(0x5C, "Stereo Out"),
            envi(0x64, "Aux 1"),
            envi(0x68, "Inst 1"),
            envi(0x6C, "Audio 1"),
            auev(8),
            auev(3),
            txsq(0x08, "Keys"),
            txsq(0x0C, "Vocal take"),
            root(4),
            record(0, 1, 0x00, 0x08, 0x68),
            record(1, 1, 0x05, 0x0C, 0x6C),
            record(2, 1, 0x00, 0, 0x64),
            record(3, 1, 0x00, 0, 0x5C),
        ])
    }

    fn list(data: &[u8]) -> Vec<(u32, u8, u8, u32)> {
        chunks::walk(data).unwrap().iter().filter(|c| c.is("Trak") && c.id == 0x4_0000 && c.payload.len() >= 15).map(|c| (c.u32_at(18).unwrap(), c.payload[0], c.payload[3], u32::from_le_bytes(c.payload[8..12].try_into().unwrap()))).collect()
    }

    #[test]
    fn hidden_tracks_are_shown_and_the_bus_rows_are_logics() {
        let (out, rep) = for_logic(&garageband()).unwrap();
        // (row 1 shown, its mute bit kept; the aux row gone; the output row the closing record)
        assert_eq!(list(&out), vec![(0, 1, 0, 0x68), (1, 1, 0x01, 0x6C), (2, 3, 0, 0x5C)]);
        assert_eq!(rep.shown, vec![1]);
        assert_eq!(rep.aux_rows, vec![0x64]);
        assert_eq!(rep.output_row, Some(0x5C));
        let cs = chunks::walk(&out).unwrap();
        let m = cs.iter().find(|c| c.is("MSeq") && c.id == 0x4_0000).unwrap();
        assert_eq!(u32::from_le_bytes(m.payload[16 + 2 + 12 + 10..16 + 2 + 12 + 14].try_into().unwrap()), 3 * 60);
        // the Aux channel object goes too, as in Logic's conversion
        assert!(!cs.iter().any(|c| c.is("Envi") && c.id >> 16 == 0x64));
    }

    #[test]
    fn strips_take_their_tracks_names() {
        let (out, rep) = for_logic(&garageband()).unwrap();
        assert_eq!(rep.renamed, vec![(0x68, "Inst 1".to_string(), "Keys".to_string()), (0x6C, "Audio 1".to_string(), "Vocal take".to_string())]);
        let p = crate::project::read_project_data(&out).unwrap();
        let names: Vec<&str> = p.tracks.iter().map(|t| t.name.as_str()).collect();
        assert_eq!(names, ["Keys", "Vocal take"]);
        // (converting again changes nothing)
        let (again, rep2) = for_logic(&out).unwrap();
        assert_eq!((again, rep2), (out, Report::default()));
    }

    #[test]
    fn garagebands_lane_settings_are_logics() {
        let (out, rep) = for_logic(&garageband()).unwrap();
        assert_eq!(rep.lane_settings, 1);
        let modes: Vec<u32> = chunks::walk(&out).unwrap().iter().filter(|c| c.is("AuEv")).map(|c| u32::from_le_bytes(c.payload[0x2C..0x30].try_into().unwrap())).collect();
        assert_eq!(modes, [0x0A, 3]);
    }

    #[test]
    fn a_logic_list_is_left_alone() {
        let f = file(&[envi(0x50, "Stereo Out"), envi(0x58, "Deluxe Classic"), root(2), record(0, 1, 0, 0, 0x58), record(1, 3, 0, 0, 0x50)]);
        let (out, rep) = for_logic(&f).unwrap();
        assert_eq!(out, f);
        assert_eq!(rep, Report::default());
    }

    /// GarageBand's fixed effect slots (an instrument in 2, effects in 7 and 12) become
    /// consecutive ones with their numbers; sends and the strip's other units stay.
    #[test]
    fn plug_ins_take_consecutive_slots() {
        let strip = |kind: u8| {
            let mut pl = vec![0u8; 0xA8 - 36 + 4 * 21];
            pl[0x3E - 36] = 21;
            pl[0x28 - 36] = kind;
            pl[0x40 - 36] = 2;
            pl[0x42 - 36] = 11;
            pl[0x71 - 36] = 0xFF;
            pl[0x73 - 36] = 0x9F;
            let mut au = chunk("AuCO", 2, 14, 0, &pl);
            au[12..16].copy_from_slice(&(41u32 << 16).to_le_bytes());
            au
        };
        let unit = |slot: u32, kind: u8, no: u16| {
            let mut pl = vec![0u8; 64];
            pl[4] = kind;
            pl[6..8].copy_from_slice(&no.to_le_bytes());
            let mut c = chunk("AuCU", 2, 14, 0x24_0000, &pl);
            c[12..16].copy_from_slice(&(41u32 << 16).to_le_bytes());
            c[16..20].copy_from_slice(&(slot << 16).to_le_bytes());
            c
        };
        let slots = |cs: &[Vec<u8>]| -> Vec<(u32, u16)> { cs[1..].iter().map(|c| (rd32(c, 16) >> 16, rd16(c, 36 + 6))).collect() };
        let used = |c: &[u8]| -> Vec<usize> { (0..c[0x3E] as usize).filter(|&k| rd32(c, 0xA8 + 4 * k) == 1).collect() };
        // an instrument strip: the instrument in 3, effects 4, 5; the setting unit 16 -> 13
        let mut cs = vec![strip(0x43), unit(0, 0, 0), unit(2, 1, 0), unit(7, 1, 5), unit(12, 1, 10), unit(16, 5, 0)];
        let mut rep = Report::default();
        compact_slots(&mut cs, &mut rep);
        assert_eq!(slots(&cs), [(0, 0), (3, 0), (4, 1), (5, 2), (13, 0)]);
        assert_eq!(used(&cs[0]), [0, 3, 4, 5, 13]);
        assert_eq!((cs[0][0x3E], cs[0][0x40], cs[0][0x42], cs[0][0x71], cs[0][0x73]), (14, 3, 7, 0xF7, 0xCF));
        assert_eq!(rep.slots_compacted, 1);
        // Studio reads it as Logic 12 numbers them: instrument 2, effects 3, 4, setting 16 (an
        // audio strip's effects stay from 3)
        let bytes = file(&cs);
        let walked = chunks::walk(&bytes).unwrap();
        let read = crate::plugin::studio_slots(walked.iter());
        let mut seen: Vec<u32> = walked.iter().filter(|c| c.is("AuCU")).map(|c| read[&c.start]).collect();
        seen.sort_unstable();
        assert_eq!(seen, [0, 2, 3, 4, 16]);
        // an audio strip's effects from slot 3
        let mut cs2 = vec![strip(0x40), unit(5, 1, 3), unit(11, 1, 9)];
        compact_slots(&mut cs2, &mut rep);
        assert_eq!(slots(&cs2), [(3, 0), (4, 1)]);
        let file2 = file(&cs2);
        let walked2 = chunks::walk(&file2).unwrap();
        let read2 = crate::plugin::studio_slots(walked2.iter());
        assert_eq!(walked2.iter().filter(|c| c.is("AuCU")).map(|c| read2[&c.start]).collect::<Vec<_>>(), [3, 4]);
        // an output strip's first effect in slot 2 (GarageBand's Remix FX): to slot 3
        let mut cs3 = vec![strip(0x4C), unit(2, 1, 0), unit(6, 1, 4)];
        compact_slots(&mut cs3, &mut rep);
        assert_eq!(slots(&cs3), [(3, 0), (4, 1)]);
        assert_eq!(cs3[0][0x70] & 0x40, 0x40);
        // (Logic's layout already: left alone)
        let before = cs.clone();
        compact_slots(&mut cs, &mut rep);
        assert_eq!(cs, before);
    }

    #[test]
    fn garagebands_default_names() {
        assert!(!default_name("Inst"));
        assert!(default_name("Audio 12"));
        assert!(!default_name("Inst 2b"));
        assert!(!default_name("Instrument 2"));
    }

    #[test]
    fn channel_names_keep_the_strip_link_even() {
        let mut pl = vec![0u8; 158];
        pl.extend(7u16.to_le_bytes());
        pl.extend(b"Inst 10\0");
        pl.extend([0x33, 0, 0, 0xFF]);
        assert_eq!(strip_link(&pl), Some(0x33));
        for name in ["Keys", "Bass 1", "Strings"] {
            let out = set_envi_name(&pl, name).unwrap();
            assert_eq!(chunks::short_string(&out, 158).as_deref(), Some(name));
            assert_eq!(strip_link(&out), Some(0x33), "{name}");
            assert_eq!(&out[out.len() - 4..], &[0x33, 0, 0, 0xFF]);
        }
    }

    /// GarageBand's master FX region automation (from a GarageBand for iOS 2.3 song and Logic
    /// 13's conversion of it): 0x50/0x40 records with continuation units become 0x51 ones.
    #[test]
    fn region_automation_is_logics() {
        let unit = |h: &str| -> Vec<u8> { (0..16).map(|i| u8::from_str_radix(&h[i * 2..i * 2 + 2], 16).unwrap()).collect() };
        let gb = ["32000000009600000000000007000000", "00000000000000880000000000000000", "50400000009600000000000029010001", "00000000000300bb0000000000000000", "00000000000000a40000000000000000", "50400000809d00000000007f28010001", "00000000000000a40000000000000000", "5040276355a000000000007f29010001", "00000000000001b50000000000000000", "1a661100000000a40000000000000000", "f1000000ffffff3f0000000000000000"];
        let logic = ["32000000009600000000000007000000", "00000000000000880000000000000000", "51000000009600000000007fea070000", "510000000096000000000000eb070000", "51000000809d00000000007fea070000", "5100276355a0000000000001eb070000", "f1000000ffffff3f0000000000000000"];
        let pl: Vec<u8> = gb.iter().flat_map(|h| unit(h)).collect();
        let (out, n) = region_automation(&pl).unwrap();
        assert_eq!(n, 3);
        assert_eq!(out, logic.iter().flat_map(|h| unit(h)).collect::<Vec<u8>>());
        // (a parameter not known: left as it is)
        let mut other = pl.clone();
        other[2 * 16 + 12] = 0x30;
        assert!(region_automation(&other).is_none());
    }
}
