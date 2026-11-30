//! A send to a bus no aux listens to yet (Sends slot ▸ Bus ▸ Bus n): Logic 13 makes the aux for
//! the bus itself. Decoded from N4x-baseline-E04-resaved -> N70 (Inst 1 sends to Bus 2) and
//! checked against E07 (the same edit to Bus 1 from E04's older save):
//!
//! - The send: a 76-byte AuCU (as mixer.rs reads it) on the sending strip's channel (header u16
//!   @0xE), slot 0 (header u32 @16 >> 16), put right after the strip's AuCO (before its units, in
//!   slot order): payload @0x10 = 1 (post fader), @0x14 = the bus number + 2, @0x2C its own UUID,
//!   @0x3C the bus's UUID. The sending AuCO's @0xA8 0 -> 1; its track's Envi @0x51 |= 2 (E07, N70).
//! - The bus (AuCO type 0x45): an unused one has no UUID (the 16 bytes after its 0xFF marker
//!   start `ee 00 00 00 00 00 80 00 80 05 00 01`): it gets a fresh one.
//! - The aux: the first unused aux AuCO (type 0x42, @0x7A = 0) goes into use: @0x3C/@0x3D 1,
//!   @0x72 |= 4, @0x7A 1, @0x80..0x84 = 00 00 (bus + 1) 00, @0x9F 2, a fresh own UUID @0xBD, then
//!   the Stereo Out reference `ee 00 00 00 00 00 80 00 80 0c 00…` (as Stereo Out's own Envi ends)
//!   and the bus's UUID (its input) @0xDD.
//! - Its mixer object: a new Envi (Logic's, 469 bytes, type 0x1224, name "Aux n") after the last
//!   Envi, id = highest Envi id + 0x40000, u32 @0x34 = id >> 16, the aux's UUID in its last 16
//!   bytes; x @0x76 = the first output-type object (0x1223) right of every other kind (N70: Stereo
//!   Out's 243); every mixer object at or right of it 84 further right (the column bytes stay).
//! - The channel list record, the "*Automation" sequence and its placement in the automation
//!   folder, and the Song's records for the Envi and the sequence: as for a new track
//!   (newtrack.rs `channel_row`, `song_records`). The Song's selection is not touched.
//!
//! Not written: Logic's N70 also changed the Click strip's AuCO @0x74 (00 -> 08; save noise, as
//! N01b) and Song bytes outside the tables (@0x102, @0x3BE.., @0x6DE, @0x9E0: they change on
//! other saves too). A strip's second send (@0xA8 for two sends, slot 1) isn't sampled: refused.

use crate::mixer::StripKind;
use crate::newtrack::{channel_row, is_strip, song_records, split, strip_uuid, trak_list, Fresh};

/// Logic's chunks for N70's edit: the send AuCU, the aux's Envi, its channel list record, its
/// "*Automation" MSeq / Trak / EvSq; then the 80-byte placement of that sequence.
const TEMPLATE: &[u8] = include_bytes!("../assets/new-aux/aux-send.bin");
const PLACEMENT: usize = 80;
const STRIPS: u32 = 0x24_0000;
const OUTPUT_REF: [u8; 16] = [0xEE, 0, 0, 0, 0, 0, 0x80, 0, 0x80, 0x0C, 0, 0, 0, 0, 0, 0];
const AUX_SHIFT: u16 = 84;

fn is(c: &[u8], t: &str) -> bool {
    [c[3], c[2], c[1], c[0]] == t.as_bytes()[..4]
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

fn fix_len(c: &mut [u8]) {
    let n = (c.len() - 36) as u64;
    c[28..36].copy_from_slice(&n.to_le_bytes());
}

pub(crate) fn kind_code(k: StripKind) -> Option<u8> {
    Some(match k {
        StripKind::Audio => 0x40,
        StripKind::Input => 0x41,
        StripKind::Aux => 0x42,
        StripKind::Instrument => 0x43,
        StripKind::Output => 0x44,
        StripKind::Bus => 0x45,
        StripKind::Master => 0x46,
        StripKind::Other(_) => return None,
    })
}

/// A strip's UUID, or None for an unused bus's placeholder.
fn own_uuid(c: &[u8]) -> Option<[u8; 16]> {
    strip_uuid(c).filter(|u| u[0] != 0xEE)
}

/// The mixer objects (Envi with byte @0x75 = 0x11) and their type (u16 @0xB8).
fn is_mixer(c: &[u8]) -> bool {
    is(c, "Envi") && c.len() >= 0xD0 && c[0x75] == 0x11
}

/// The first send of strip (type `typ`, number `number`) to bus `bus` (from 0 = Bus 1), with
/// Logic's new aux for the bus when no aux listens to it yet. Returns the new bytes.
pub fn add_send(data: &[u8], typ: u8, number: u16, bus: u16) -> Result<Vec<u8>, String> {
    crate::chunks::walk(data).map_err(|e| e.to_string())?;
    let mut cs = split(&data[24..])?;
    let t = {
        // (the placement is the template's tail, not a chunk)
        let (chunks, place) = TEMPLATE.split_at(TEMPLATE.len() - PLACEMENT);
        let mut v = split(chunks).expect("the aux template walks");
        v.push(place.to_vec());
        v
    };
    let (send_t, envi_t, chan_t, seq_t, place_t) = (&t[0], &t[1], &t[2], &t[3..6], &t[6]);
    let mut fresh = Fresh { salt: data.len() as u64 ^ ((bus as u64) << 40) ^ ((number as u64) << 32) ^ typ as u64, n: 0 };

    let at_strip = |cs: &[Vec<u8>], ty: u8, n: u16| cs.iter().position(|c| is_strip(c) && id(c) == STRIPS && c[0x28] == ty && rd16(c, 0x2A) == n);
    let from = at_strip(&cs, typ, number).ok_or("no such sending strip")?;
    if cs[from].len() < 0xAC || cs[from][0xA8] != 0 {
        return Err("the strip already has a send (a second send isn't decoded)".into());
    }
    let from_uuid = own_uuid(&cs[from]).ok_or("the sending strip has no UUID")?;
    let bus_at = at_strip(&cs, 0x45, bus).ok_or("no such bus")?;
    let bus_uuid = match own_uuid(&cs[bus_at]) {
        Some(u) => u,
        None => {
            let u = fresh.next();
            let o = cs[bus_at].len() - 48;
            cs[bus_at][o..o + 16].copy_from_slice(&u);
            u
        }
    };
    // an aux already listening to the bus (its last reference)?
    let has_aux = cs.iter().any(|c| is_strip(c) && c[0x28] == 0x42 && c[0x7A] != 0 && c.len() >= 0xED && c[0xDD..0xED] == bus_uuid);

    // --- the send --------------------------------------------------------------------------
    let mut send = send_t.clone();
    let ch_field = rd16(&cs[from], 0xE);
    wr16(&mut send, 0xE, ch_field);
    wr32(&mut send, 16, 0);
    send[36 + 0x14] = (bus + 2) as u8;
    send[36 + 0x2C..36 + 0x3C].copy_from_slice(&fresh.next());
    send[36 + 0x3C..36 + 0x4C].copy_from_slice(&bus_uuid);
    cs[from][0xA8] = 1;
    cs.insert(from + 1, send);
    if let Some(e) = cs.iter_mut().find(|c| is_mixer(c) && c[c.len() - 16..] == from_uuid) {
        e[0x51] |= 2;
    }
    if has_aux {
        return Ok(join(data, &cs));
    }

    // --- the aux strip -------------------------------------------------------------------------
    let aux = cs.iter().position(|c| is_strip(c) && id(c) == STRIPS && c[0x28] == 0x42 && c[0x7A] == 0 && c.len() >= 0xED).ok_or("no unused aux strip")?;
    let aux_number = rd16(&cs[aux], 0x2A);
    let aux_uuid = fresh.next();
    {
        let a = &mut cs[aux];
        a[0x3C] = 1;
        a[0x3D] = 1;
        a[0x72] |= 4;
        a[0x7A] = 1;
        a[0x80..0x84].copy_from_slice(&[0, 0, (bus + 1) as u8, 0]);
        a[0x9F] = 2;
        a[0xBD..0xCD].copy_from_slice(&aux_uuid);
        a[0xCD..0xDD].copy_from_slice(&OUTPUT_REF);
        a[0xDD..0xED].copy_from_slice(&bus_uuid);
    }

    // --- its mixer object ------------------------------------------------------------------------
    let typ_of = |c: &[u8]| rd16(c, 0xB8);
    let others = cs.iter().filter(|c| is_mixer(c) && typ_of(c) != 0x1223).map(|c| rd16(c, 0x76)).max().unwrap_or(0);
    let new_x = cs.iter().filter(|c| is_mixer(c) && typ_of(c) == 0x1223 && rd16(c, 0x76) > others).map(|c| rd16(c, 0x76)).min().unwrap_or(others + AUX_SHIFT);
    let old_x: std::collections::HashMap<u32, u16> = cs.iter().filter(|c| is_mixer(c)).map(|c| (id(c) >> 16, rd16(c, 0x76))).collect();
    for c in cs.iter_mut().filter(|c| is_mixer(c)) {
        let x = rd16(c, 0x76);
        if x >= new_x {
            wr16(c, 0x76, x + AUX_SHIFT);
        }
    }
    let channel_id = cs.iter().filter(|c| is(c, "Envi")).map(|c| id(c)).max().ok_or("no Envi")? + 0x4_0000;
    let ch = channel_id >> 16;
    let mut envi = envi_t.clone();
    let name = format!("Aux {}", aux_number + 1);
    let end = crate::newtrack::name_end(&envi, 0xC2);
    let mut nm = (name.len() as u16).to_le_bytes().to_vec();
    nm.extend_from_slice(name.as_bytes());
    if name.len() & 1 == 1 {
        nm.push(0);
    }
    envi.splice(0xC2..end, nm);
    wr32(&mut envi, 8, channel_id);
    wr32(&mut envi, 0x34, ch);
    wr16(&mut envi, 0x76, new_x);
    let n = envi.len();
    envi[n - 16..].copy_from_slice(&aux_uuid);
    fix_len(&mut envi);
    let mut last = cs.iter().rposition(|c| is(c, "Envi")).unwrap();
    while cs.get(last + 1).is_some_and(|c| is(c, "AuEv")) {
        last += 1;
    }
    cs.insert(last + 1, envi);

    // --- the channel list, automation, Song ----------------------------------------------------------
    trak_list(&cs, 0x8_0000).ok_or("the project has no channel list")?;
    let (seq, seq_type) = channel_row(&mut cs, ch, new_x, &old_x, chan_t, place_t, seq_t, &mut fresh)?;
    let recs = [(20, ch, fresh.next()), (seq_type as u32, seq >> 16, fresh.next())];
    let song = song_records(&mut cs, &recs)?;
    fix_len(song);
    Ok(join(data, &cs))
}

fn join(data: &[u8], cs: &[Vec<u8>]) -> Vec<u8> {
    let body = cs.concat();
    let mut out = data[..24].to_vec();
    out[0x10..0x14].copy_from_slice(&(body.len() as u32).to_le_bytes());
    out.extend(body);
    out
}

/// The project's new sends (by sending strip and bus, against `before`) put into `data` with
/// `add_send`; `q`'s mixer then as the new file reads it, with `q`'s strip settings and send
/// levels carried over (by strip kind and number). Sends that can't be written go to `left`.
pub(crate) fn new_sends(before: &crate::Project, data: &mut Vec<u8>, q: &mut crate::Project, left: &mut Vec<String>) {
    let key = |m: &crate::mixer::Mixer, s: &crate::mixer::Send| m.strips.get(s.from).map(|x| (x.kind, x.number, s.bus));
    let had: Vec<_> = before.mixer.sends.iter().filter_map(|s| key(&before.mixer, s)).collect();
    let mut done = false;
    for s in &q.mixer.sends {
        let Some(k) = key(&q.mixer, s) else { continue };
        if had.contains(&k) || !matches!(k.0, StripKind::Instrument | StripKind::Audio) {
            continue;
        }
        match add_send(data, kind_code(k.0).unwrap(), k.1, k.2 as u16) {
            Ok(d) => {
                *data = d;
                done = true;
            }
            Err(e) => left.push(format!("send to Bus {} ({e})", k.2 + 1)),
        }
    }
    if !done {
        return;
    }
    let Ok(now) = crate::project::read_project_data(data) else { return };
    let mut m = now.mixer.clone();
    for st in m.strips.iter_mut() {
        if let Some(x) = q.mixer.strips.iter().find(|x| x.kind == st.kind && x.number == st.number) {
            let (channel, name, input_bus, output_bus) = (st.channel, st.name.clone(), st.input_bus, st.output_bus);
            *st = x.clone();
            st.channel = channel;
            if st.kind == StripKind::Aux && x.name.is_empty() {
                st.name = name;
            }
            (st.input_bus, st.output_bus) = (input_bus.or(x.input_bus), output_bus.or(x.output_bus));
        }
    }
    for s in m.sends.iter_mut() {
        let k = key(&now.mixer, s);
        if let Some(x) = q.mixer.sends.iter().find(|x| key(&q.mixer, x) == k) {
            (s.level_db, s.pre) = (x.level_db, x.pre);
        }
    }
    m.groups = q.mixer.groups.clone();
    q.mixer = m;
}
