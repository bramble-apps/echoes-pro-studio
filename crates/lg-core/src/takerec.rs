//! Audio take folders and Quick Swipe comps as Logic saves them (sample files N58: two takes
//! recorded on Audio 1; N59: comp A of both).
//!
//! The track's sequence holds one region record for the folder (unit 2 byte 0 = the folder's
//! MSeq id >> 16). The folder's own EvSq holds one 5-unit record per take lane (unit 0: kind
//! 0x24 at the folder start, byte 12 bit 0x10 = not playing; unit 1 byte 4 = the lane, 1 at the
//! top = newest; unit 2: u32 @0 = the take's region-automation ("RBA Sequence") MSeq id >> 16,
//! u32 @8 = which AuRg of the file (from 0), u32 @12 = the file's AuFl id >> 16), then one
//! 5-unit record per comp section (unit 0 at the section's start; unit 1 byte 4 = lanes + 1;
//! unit 2 as a take's, the RBA only on the first section; unit 4 the crossfade bytes), then the
//! end unit. Each section has its own AuRg: a copy of its take's with the file window cut to
//! the section (offset @6, length @0x16 in samples), named "Comp A", its start and end
//! (ticks from the event origin) 0x4F / 0x47 bytes before its end, a fresh UUID. With a comp
//! playing, every take's AuRg byte 5 = 2 (not playing). An AuFl counts its AuRgs @0x246. The
//! folder has one Trak per lane (byte 0x2B = 0x0C on the playing one, byte 3 bit 0x08 on the
//! others; a comp lane's byte 0 = 6) and its MSeq @0x24 = 60 per lane.

use crate::chunks;
use crate::writeback::{aurg_uuid_at, fresh_uuid, set_short_string};

const REC: usize = 80;
/// Region records count from one bar before the events' origin.
const EVENT_SHIFT: u32 = 3840;
const AURG_NAME: usize = 0x4a;
const AUFL_COUNT: usize = 0x246;

pub const COMMANDS: &[&str] = &[];

/// A comp section: from take `take` (lane order, as in the folder), ticks from the folder start.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Section {
    pub take: usize,
    pub start: u32,
    pub end: u32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Folder {
    /// The folder's MSeq / EvSq id.
    pub id: u32,
    pub takes: Vec<[u8; REC]>,
    /// The playing comp's sections (empty: a whole take plays).
    pub comp: Vec<Section>,
    pub comp_name: String,
    read: Vec<Section>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Folders {
    pub folders: Vec<Folder>,
    /// Take folders recorded here, to be written as Logic's (make_folder).
    pub new: Vec<NewFolder>,
    /// Samples per tick at the project's tempo and rate (0: 120 BPM, 48 kHz).
    pub samples_per_tick: f64,
}

fn u32_at(p: &[u8], o: usize) -> u32 {
    p.get(o..o + 4).map_or(0, |b| u32::from_le_bytes(b.try_into().unwrap()))
}

fn pos_of(u0: &[u8]) -> u32 {
    u32_at(u0, 4)
}

/// A record's AuRg: (AuFl / AuRg id, which AuRg of that id from 0).
fn audio_of(r: &[u8]) -> (u32, u32) {
    (u32_at(r, 44) << 16, u32_at(r, 40))
}

pub(crate) fn is_rec(p: &[u8]) -> bool {
    p.len() >= REC && p[0] == 0x24 && p[7] == 0 && p[23] == 0x89 && p[39] == 0xbc && p[55] == 0x8a && p[71] == 0x89
}

impl Folder {
    fn parse(id: u32, p: &[u8], aurg_len: &dyn Fn((u32, u32)) -> u32, spt: f64) -> Option<Folder> {
        let mut takes = Vec::new();
        let mut secs = Vec::new();
        let mut at = 0;
        while at + REC <= p.len() && is_rec(&p[at..]) {
            let r: [u8; REC] = p[at..at + REC].try_into().unwrap();
            // (a section's unit 4 carries its crossfade bytes; a take's is empty)
            if secs.is_empty() && r[72] == 0 {
                takes.push(r);
            } else {
                secs.push(r);
            }
            at += REC;
        }
        if takes.len() < 2 || p[at..].first() != Some(&0xf1) {
            return None;
        }
        let start = pos_of(&takes[0]);
        let mut comp: Vec<Section> = Vec::new();
        for r in &secs {
            let a = audio_of(r);
            let take = takes.iter().position(|t| audio_of(t).0 == a.0)?;
            let s = pos_of(r).checked_sub(start)?;
            comp.push(Section { take, start: s, end: s + (aurg_len(a) as f64 / spt).round() as u32 });
        }
        Some(Folder { id, takes, read: comp.clone(), comp, comp_name: "Comp A".into() })
    }
}

/// The take folders in a ProjectData file.
pub fn read(data: &[u8], samples_per_tick: f64) -> Folders {
    let spt = if samples_per_tick > 0.0 { samples_per_tick } else { 25.0 };
    let mut f = Folders { folders: Vec::new(), new: Vec::new(), samples_per_tick: spt };
    let Ok(all) = chunks::walk(data) else { return f };
    let mut aurgs: std::collections::HashMap<(u32, u32), u32> = Default::default();
    let mut n: std::collections::HashMap<u32, u32> = Default::default();
    for c in all.iter().filter(|c| c.is("AuRg")) {
        let k = n.entry(c.id).or_default();
        aurgs.insert((c.id, *k), u32_at(c.payload, 0x16));
        *k += 1;
    }
    let len = |a: (u32, u32)| aurgs.get(&a).copied().unwrap_or(0);
    for c in all.iter().filter(|c| c.is("EvSq") && is_rec(c.payload)) {
        if let Some(x) = Folder::parse(c.id, c.payload, &len, spt) {
            f.folders.push(x);
        }
    }
    f
}

struct Item {
    head: Vec<u8>,
    pl: Vec<u8>,
}

impl Item {
    fn tag(&self) -> [u8; 4] {
        [self.head[3], self.head[2], self.head[1], self.head[0]]
    }
    fn is(&self, t: &str) -> bool {
        &self.tag() == t.as_bytes()
    }
    fn id(&self) -> u32 {
        u32_at(&self.head, 8)
    }
}

fn items(data: &[u8]) -> Vec<Item> {
    chunks::walk(data).map(|v| v.iter().map(|c| Item { head: c.raw[..36].to_vec(), pl: c.payload.to_vec() }).collect()).unwrap_or_default()
}

fn assemble(data: &[u8], it: &[Item]) -> Vec<u8> {
    let mut out = data[..24].to_vec();
    for i in it {
        let mut h = i.head.clone();
        h[28..36].copy_from_slice(&(i.pl.len() as u64).to_le_bytes());
        out.extend(h);
        out.extend_from_slice(&i.pl);
    }
    let body = (out.len() - 24) as u32;
    out[0x10..0x14].copy_from_slice(&body.to_le_bytes());
    out
}

/// `data` with each folder's new comp written (a folder whose comp is as read is left alone;
/// replacing a comp Logic made isn't written: its name is returned).
pub fn write(f: &Folders, data: &[u8]) -> (Vec<u8>, Vec<String>) {
    let mut out = data.to_vec();
    let mut left = Vec::new();
    for (k, fo) in f.folders.iter().enumerate() {
        if fo.comp == fo.read {
            continue;
        }
        if !fo.read.is_empty() || fo.comp.is_empty() {
            left.push(format!("take folder comp ({})", fo.comp_name));
            continue;
        }
        match write_comp(&out, fo, f.samples_per_tick, k as u64) {
            Some(d) => out = d,
            None => left.push(format!("take folder comp ({})", fo.comp_name)),
        }
    }
    for (k, nf) in f.new.iter().enumerate() {
        match make_folder(&out, nf, f.samples_per_tick, 1000 + k as u64) {
            Some(d) => out = d,
            None => left.push(format!("take folder on {}", nf.track_name)),
        }
    }
    (out, left)
}

/// One recorded take: its audio file (in the project's Audio Files) and the region's window.
#[derive(Clone, Debug, PartialEq)]
pub struct TakeAudio {
    pub file_name: String,
    pub frames: u32,
    pub rate: u32,
    pub channels: u16,
    pub bits: u16,
    /// Where the sample data starts in the file (bytes).
    pub data_at: u32,
    /// The region's window in the file, samples.
    pub offset: u32,
    pub length: u32,
}

/// A take folder made by recording takes on an audio track that had no audio yet (N58).
#[derive(Clone, Debug, PartialEq)]
pub struct NewFolder {
    pub track_name: String,
    /// The track's region sequence (EvSq id, which one from 1).
    pub seq: (u32, usize),
    /// The track's row id (its Trak byte 8 in that sequence; region records' unit 1 byte 0).
    pub row: u8,
    /// The folder's start (region-record ticks: 34560 = bar 1).
    pub start: u32,
    /// The takes in recording order (the last one plays, on the top lane).
    pub takes: Vec<TakeAudio>,
    /// The folder's and the pending region-automation sequence's ids (None: the lowest free).
    pub ids: Option<(u32, u32)>,
}

/// An AIFF file's (frames, rate, channels, bits, where its sample data starts).
pub fn aiff_format(d: &[u8]) -> Option<(u32, u32, u16, u16, u32)> {
    if d.get(0..4)? != b"FORM" || d.get(8..12)? != b"AIFF" {
        return None;
    }
    let (mut at, mut fmt, mut data) = (12usize, None, None);
    while at + 8 <= d.len() {
        let n = u32::from_be_bytes(d[at + 4..at + 8].try_into().ok()?) as usize;
        match &d[at..at + 4] {
            b"COMM" => {
                let c = d.get(at + 8..at + 26)?;
                let ch = u16::from_be_bytes([c[0], c[1]]);
                let frames = u32::from_be_bytes(c[2..6].try_into().ok()?);
                let bits = u16::from_be_bytes([c[6], c[7]]);
                let exp = (u16::from_be_bytes([c[8], c[9]]) & 0x7fff) as i32 - 16383;
                let mant = u64::from_be_bytes(c[10..18].try_into().ok()?);
                let rate = (mant as f64 * 2f64.powi(exp - 63)).round() as u32;
                fmt = Some((frames, rate, ch, bits));
            }
            b"SSND" => {
                let off = u32::from_be_bytes(d.get(at + 8..at + 12)?.try_into().ok()?);
                data = Some(at as u32 + 16 + off);
                break;
            }
            _ => {}
        }
        at += 8 + n + (n & 1);
    }
    let (f, r, c, b) = fmt?;
    Some((f, r, c, b, data?))
}

const TPL: &[u8] = include_bytes!("takerec_tpl.bin");

/// The template chunks (Logic's own, from a recording): AuFl, AuRg, RBA MSeq / Trak / EvSq,
/// folder MSeq, lane Trak, empty Trak.
fn templates() -> Vec<Item> {
    let mut out = Vec::new();
    let mut at = 0;
    while at + 36 <= TPL.len() {
        let n = u64::from_le_bytes(TPL[at + 28..at + 36].try_into().unwrap()) as usize;
        out.push(Item { head: TPL[at..at + 36].to_vec(), pl: TPL[at + 36..at + 36 + n].to_vec() });
        at += 36 + n;
    }
    out
}

fn with_id(t: &Item, id: u32) -> Item {
    let mut head = t.head.clone();
    head[8..12].copy_from_slice(&id.to_le_bytes());
    Item { head, pl: t.pl.clone() }
}

/// A short (u16 length + ASCII) name at `off` replaced, kept padded to an even length.
fn set_name(pl: &[u8], off: usize, name: &str) -> Option<Vec<u8>> {
    let mut pl = pl.to_vec();
    let was = u16::from_le_bytes([pl[off], pl[off + 1]]) as usize;
    if was % 2 == 1 {
        pl.remove(off + 2 + was);
    }
    let mut pl = set_short_string(&pl, off, name)?;
    if name.len() % 2 == 1 {
        pl.insert(off + 2 + name.len(), 0);
    }
    Some(pl)
}

fn make_folder(data: &[u8], nf: &NewFolder, spt: f64, seed: u64) -> Option<Vec<u8>> {
    let t = templates();
    let (aufl, aurg, rba_m, rba_t, rba_e, fol_m, lane_t, end_t) = (&t[0], &t[1], &t[2], &t[3], &t[4], &t[5], &t[6], &t[7]);
    let mut it = items(data);
    let n = nf.takes.len();
    if n == 0 {
        return None;
    }
    let ticks = |s: u32| (s as f64 / spt).round() as u32;
    let used: std::collections::HashSet<u32> = it.iter().filter(|i| i.is("MSeq")).map(|i| i.id()).collect();
    let mut free = (1..0x400u32).map(|k| k << 18).filter(|x| !used.contains(x));
    let rbas: Vec<u32> = (0..n).map(|_| free.next()).collect::<Option<_>>()?;
    let (folder, pending) = match nf.ids {
        Some(x) => x,
        None => (free.next()?, free.next()?),
    };
    // the files and their regions (before the score styles, as Logic puts its first ones)
    let first_file = it.iter().filter(|i| i.is("AuFl")).map(|i| i.id() + 0x40000).max().unwrap_or(0);
    let files: Vec<u32> = (0..n as u32).map(|k| first_file + (k << 18)).collect();
    let mut audio = Vec::new();
    for (k, a) in nf.takes.iter().enumerate() {
        let mut f = with_id(aufl, files[k]);
        let old = u16::from_le_bytes([f.pl[8], f.pl[9]]) as usize;
        let rest = f.pl[10 + 2 * old..].to_vec();
        let mut pl = f.pl[..8].to_vec();
        let units: Vec<u16> = a.file_name.encode_utf16().collect();
        pl.extend_from_slice(&(units.len() as u16).to_le_bytes());
        for u in &units {
            pl.extend_from_slice(&u.to_le_bytes());
        }
        let e = pl.len();
        pl.extend_from_slice(&rest);
        // (for an AIFF Logic keeps the file's length up to the end of its samples, and half of it)
        let through = a.data_at + a.frames * a.channels as u32 * a.bits as u32 / 8;
        pl[e + 406..e + 410].copy_from_slice(&through.to_le_bytes());
        pl[e + 464..e + 468].copy_from_slice(&a.data_at.to_le_bytes());
        pl[e + 468..e + 472].copy_from_slice(&(through / 2).to_le_bytes());
        pl[e + 476..e + 480].copy_from_slice(&a.rate.to_le_bytes());
        pl[e + 480..e + 482].copy_from_slice(&a.channels.to_le_bytes());
        pl[e + 482..e + 484].copy_from_slice(&a.bits.to_le_bytes());
        // (the take's number, and the next take's file)
        pl[e + 0x200..e + 0x204].copy_from_slice(&(k as u32 + 1).to_le_bytes());
        let next = files.get(k + 1).map_or(u32::MAX, |x| x >> 16);
        pl[e + 0x206..e + 0x20a].copy_from_slice(&next.to_le_bytes());
        f.pl = pl;
        audio.push(f);
        let mut r = with_id(aurg, files[k]);
        r.head[12..16].fill(0);
        let mut pl = set_name(&r.pl, AURG_NAME, &nf.track_name)?;
        pl[4] = k as u8 + 1;
        pl[5] = if k + 1 == n { 0 } else { 2 };
        pl[6..10].copy_from_slice(&a.offset.to_le_bytes());
        pl[0x16..0x1a].copy_from_slice(&a.length.to_le_bytes());
        pl[0x26] = k as u8;
        for (j, b) in pl[0x2a..0x32].iter_mut().enumerate() {
            *b ^= ((seed + k as u64 + 1).wrapping_mul(0x9E37_79B9_7F4A_7C15) >> (8 * j)) as u8 | 1;
        }
        let u = aurg_uuid_at(&pl)?;
        pl[u..u + 16].copy_from_slice(&fresh_uuid(seed * 64 + k as u64));
        pl[u + 24..u + 28].copy_from_slice(&(k as u32 + 1).to_le_bytes());
        r.pl = pl;
        audio.push(r);
    }
    let at = match it.iter().rposition(|i| i.is("AuRg") || i.is("AuFl")) {
        Some(x) => x + 1,
        None => it.iter().position(|i| i.is("Styl"))?,
    };
    for (j, x) in audio.into_iter().enumerate() {
        it.insert(at + j, x);
    }
    // the sequences: region automation per take, the folder (lanes newest first), a pending RBA
    let lanes: Vec<usize> = (0..n).rev().collect();
    let mut seqs = Vec::new();
    for k in 0..n {
        let lane = n - k;
        let mut m = with_id(rba_m, rbas[k]);
        m.pl[0x5a..0x5e].copy_from_slice(&ticks(nf.takes[k].length).to_le_bytes());
        m.pl[0xea] = nf.row;
        m.pl[0xf2..0xf4].copy_from_slice(&(-(lane as i16)).to_le_bytes());
        seqs.extend([m, with_id(rba_t, rbas[k]), with_id(rba_e, rbas[k])]);
    }
    let mut m = with_id(fol_m, folder);
    m.pl = set_name(&m.pl, 16, &nf.track_name)?;
    let ne = 18 + nf.track_name.len() + nf.track_name.len() % 2;
    m.pl[0x24..0x26].copy_from_slice(&(60 * n as u16).to_le_bytes());
    m.pl[ne + 60..ne + 64].copy_from_slice(&ticks(nf.takes[n - 1].length).to_le_bytes());
    seqs.push(m);
    for (j, _) in lanes.iter().enumerate() {
        let mut l = with_id(lane_t, folder);
        l.pl[0x18..0x28].copy_from_slice(&fresh_uuid(seed * 64 + 32 + j as u64));
        if j > 0 {
            l.pl[3] |= 0x08;
            l.pl[0x28] = 0;
            l.pl[0x2b] = 0;
            l.pl[0x34..0x38].fill(0xff);
        }
        seqs.push(l);
    }
    seqs.push(with_id(end_t, folder));
    let mut ev = Vec::new();
    for (j, &k) in lanes.iter().enumerate() {
        let mut r = [0u8; REC];
        r[0] = 0x24;
        r[2..8].copy_from_slice(&((nf.start as u64) << 16).to_le_bytes()[..6]);
        if j > 0 {
            r[12] = 0x10;
        } else {
            r[15] = 0x20;
        }
        r[16] = nf.row;
        r[20] = j as u8 + 1;
        r[23] = 0x89;
        r[28..32].copy_from_slice(&[0xff, 0xff, 0xff, 0x3f]);
        r[32..36].copy_from_slice(&(rbas[k] >> 16).to_le_bytes());
        r[39] = 0xbc;
        r[44..48].copy_from_slice(&(files[k] >> 16).to_le_bytes());
        r[48..56].copy_from_slice(&[0, 6, 0, 0, 0, 0, 6, 0x8a]);
        r[56] = 1;
        r[71] = 0x89;
        ev.extend_from_slice(&r);
    }
    ev.extend_from_slice(&[0xf1, 0, 0, 0, 0xff, 0xff, 0xff, 0x3f, 0, 0, 0, 0, 0, 0, 0, 0]);
    let mut e = with_id(rba_e, folder);
    e.pl = ev;
    seqs.push(e);
    let mut pm = with_id(rba_m, pending);
    pm.pl[0x5a..0x5e].copy_from_slice(&ticks(nf.takes[0].length).to_le_bytes());
    pm.pl[0xea] = 0;
    pm.pl[0xf2..0xf4].copy_from_slice(&1i16.to_le_bytes());
    seqs.extend([pm, with_id(rba_t, pending), with_id(rba_e, pending)]);
    let at = it.iter().rposition(|i| i.is("EvSq") && i.id() != 0 && i.id() < 0x100_0000)? + 1;
    for (j, x) in seqs.into_iter().enumerate() {
        it.insert(at + j, x);
    }
    // the track's sequence: the folder's region record; the track's row marked
    let (sid, occ) = nf.seq;
    let x = it.iter().enumerate().filter(|(_, i)| i.is("EvSq") && i.id() == sid).nth(occ.checked_sub(1)?)?.0;
    let mut r = [0u8; REC];
    r[0] = 0x20;
    r[2..8].copy_from_slice(&((nf.start as u64) << 16).to_le_bytes()[..6]);
    r[16] = nf.row;
    r[20] = n as u8;
    r[23] = 0x89;
    r[28..32].copy_from_slice(&[0xff, 0xff, 0xff, 0x3f]);
    r[32..36].copy_from_slice(&(folder >> 16).to_le_bytes());
    r[39] = 0x88;
    r[48..56].copy_from_slice(&[0, 6, 0, 0, 0, 0, 6, 0x8a]);
    r[71] = 0x88;
    let end = it[x].pl.len().checked_sub(16)?;
    it[x].pl.splice(end..end, r);
    let ms = it.iter().enumerate().filter(|(_, i)| i.is("MSeq") && i.id() == sid).nth(occ - 1)?.0;
    for i in it[ms + 1..x].iter_mut().filter(|i| i.is("Trak") && i.pl.len() > 0x2b && i.pl[8] == nf.row) {
        i.pl[2] = 0x1c;
        i.pl[0x28] = 0x30;
    }
    Some(assemble(data, &it))
}

fn write_comp(data: &[u8], fo: &Folder, spt: f64, seed: u64) -> Option<Vec<u8>> {
    let mut it = items(data);
    let fseq = it.iter().position(|i| i.is("EvSq") && i.id() == fo.id)?;
    let start = pos_of(&fo.takes[0]);
    let lanes = fo.takes.len();
    let samples = |t: u32| (t as f64 * spt).round() as u32;
    // the takes' AuRgs: not playing
    let nth = |it: &[Item], (id, k): (u32, u32)| it.iter().enumerate().filter(|(_, i)| i.is("AuRg") && i.id() == id).nth(k as usize).map(|(x, _)| x);
    for t in &fo.takes {
        let x = nth(&it, audio_of(t))?;
        it[x].pl[5] = 2;
    }
    // the region-automation sequence for the first section: the takes' (lowest) copied, the
    // unreferenced one Logic keeps for the next region dropped
    let rbas: Vec<u32> = fo.takes.iter().map(|t| u32_at(t, 32) << 16).collect();
    let model = *rbas.iter().min()?;
    let new_rba = rbas.iter().max()? + 0x40000;
    let pending: Vec<u32> = it.iter().filter(|i| i.is("MSeq") && i.pl.get(16..30) == Some(&b"\x0c\x00RBA Sequence"[..]) && i.pl.get(0xea) == Some(&0) && !rbas.contains(&i.id())).map(|i| i.id()).collect();
    it.retain(|i| !((i.is("MSeq") || i.is("Trak") || i.is("EvSq")) && pending.contains(&i.id())));
    let ord = it.iter().filter(|i| i.is("MSeq") && rbas.contains(&i.id())).map(|i| i16::from_le_bytes([i.pl[0xf2], i.pl[0xf3]])).min()?;
    let at = it.iter().rposition(|i| rbas.contains(&i.id()))? + 1;
    let triple: Vec<Item> = it.iter().filter(|i| i.id() == model && (i.is("MSeq") || i.is("Trak") || i.is("EvSq"))).map(|i| {
        let mut h = i.head.clone();
        h[8..12].copy_from_slice(&new_rba.to_le_bytes());
        let mut pl = i.pl.clone();
        if i.is("MSeq") {
            let s = &fo.comp[0];
            pl[0x5a..0x5e].copy_from_slice(&(s.end - s.start).to_le_bytes());
            pl[0xf2..0xf4].copy_from_slice(&(ord - 1).to_le_bytes());
        }
        Item { head: h, pl }
    }).collect();
    for (n, t) in triple.into_iter().enumerate() {
        it.insert(at + n, t);
    }
    // one AuRg per section
    let mut refs = Vec::new();
    for (n, s) in fo.comp.iter().enumerate() {
        let (id, k) = audio_of(fo.takes.get(s.take)?);
        let x = nth(&it, (id, k))?;
        let count = it.iter().filter(|i| i.is("AuRg") && i.id() == id).count() as u32;
        let mut pl = it[x].pl.clone();
        pl[5] = 0;
        let off = u32_at(&pl, 6) + samples(s.start);
        pl[6..10].copy_from_slice(&off.to_le_bytes());
        pl[0x16..0x1a].copy_from_slice(&(samples(s.end) - samples(s.start)).to_le_bytes());
        // (names padded to an even length)
        let was = u16::from_le_bytes([pl[AURG_NAME], pl[AURG_NAME + 1]]) as usize;
        if was % 2 == 1 {
            pl.remove(AURG_NAME + 2 + was);
        }
        let mut pl = set_short_string(&pl, AURG_NAME, &fo.comp_name)?;
        if fo.comp_name.len() % 2 == 1 {
            pl.insert(AURG_NAME + 2 + fo.comp_name.len(), 0);
        }
        let len = pl.len();
        pl[len - 0x55..len - 0x51].copy_from_slice(&count.to_le_bytes());
        let abs = start;
        pl[len - 0x4f..len - 0x4b].copy_from_slice(&(abs + s.start + EVENT_SHIFT).to_le_bytes());
        pl[len - 0x47..len - 0x43].copy_from_slice(&(abs + s.end + EVENT_SHIFT).to_le_bytes());
        let u = aurg_uuid_at(&pl)?;
        pl[u..u + 16].copy_from_slice(&fresh_uuid(seed * 64 + n as u64));
        // (the take's number moves up one field: a section's points at the take it comes from)
        let t: [u8; 4] = pl[u + 24..u + 28].try_into().ok()?;
        pl[u + 20..u + 24].copy_from_slice(&t);
        pl[u + 24..u + 28].fill(0);
        let mut head = it[x].head.clone();
        head[12..16].copy_from_slice(&(count << 16).to_le_bytes());
        let last = it.iter().rposition(|i| i.is("AuRg") && i.id() == id)?;
        it.insert(last + 1, Item { head, pl });
        refs.push((id, count));
    }
    // the files' region counts
    let counts: Vec<(u32, u32)> = it.iter().filter(|i| i.is("AuFl")).map(|f| (f.id(), it.iter().filter(|r| r.is("AuRg") && r.id() == f.id()).count() as u32)).collect();
    for (id, c) in counts {
        if let Some(f) = it.iter_mut().find(|i| i.is("AuFl") && i.id() == id) {
            if f.pl.len() > AUFL_COUNT && refs.iter().any(|r| r.0 == id) {
                f.pl[AUFL_COUNT] = c as u8;
            }
        }
    }
    // the folder's records: takes not playing, the sections after them
    let fseq = it.iter().position(|i| i.is("EvSq") && i.id() == fo.id).unwrap_or(fseq);
    let old = it[fseq].pl.clone();
    let mut pl = Vec::new();
    for t in &fo.takes {
        let mut r = *t;
        r[12] |= 0x10;
        pl.extend_from_slice(&r);
    }
    let last = fo.comp.len() - 1;
    for (n, (s, &(id, k))) in fo.comp.iter().zip(&refs).enumerate() {
        let t = &fo.takes[s.take];
        let mut r = [0u8; REC];
        r[0] = 0x24;
        r[2..8].copy_from_slice(&(((start + s.start) as u64) << 16).to_le_bytes()[..6]);
        r[16] = t[16];
        r[20] = (lanes + 1) as u8;
        r[23] = 0x89;
        if n > 0 {
            r[28..32].copy_from_slice(&[0xff, 0xff, 0xff, 0x3f]);
        }
        let rba = if n == 0 { new_rba >> 16 } else { u32::MAX };
        r[32..36].copy_from_slice(&rba.to_le_bytes());
        r[39] = 0xbc;
        r[40..44].copy_from_slice(&k.to_le_bytes());
        r[44..48].copy_from_slice(&(id >> 16).to_le_bytes());
        r[48..64].copy_from_slice(&t[48..64]);
        r[71] = 0x89;
        // crossfades: into every section but the first, out of every one but the last
        if n > 0 {
            r[66] = 0x80;
        }
        if n < last {
            r[67] = 5;
            r[72] = 0x14;
        } else {
            r[72] = 0x0a;
        }
        if n == 0 {
            r[76] = 0x0a;
        }
        pl.extend_from_slice(&r);
    }
    pl.extend_from_slice(&old[(fo.takes.len() + fo.read.len()) * REC..]);
    it[fseq].pl = pl;
    // lanes: the comp lane after the take lanes, playing
    let traks: Vec<usize> = it.iter().enumerate().filter(|(_, i)| i.is("Trak") && i.id() == fo.id && i.pl.len() > 0x2b).map(|(x, _)| x).collect();
    let playing = *traks.iter().find(|&&x| it[x].pl[0x2b] == 0x0c).or(traks.first())?;
    let mut lane = Item { head: it[playing].head.clone(), pl: it[playing].pl.clone() };
    lane.pl[0] = 6;
    lane.pl[24..40].copy_from_slice(&fresh_uuid(seed * 64 + 63));
    it[playing].pl[3] |= 0x08;
    it[playing].pl[0x2b] = 0;
    let after = *traks.last()? + 1;
    it.insert(after, lane);
    if let Some(m) = it.iter_mut().find(|i| i.is("MSeq") && i.id() == fo.id) {
        let h = u16::from_le_bytes([m.pl[0x24], m.pl[0x25]]) as usize * (lanes + 1) / lanes;
        m.pl[0x24..0x26].copy_from_slice(&(h as u16).to_le_bytes());
    }
    Some(assemble(data, &it))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::r8::{check, edited, k, sample, Key};

    thread_local! { static COMP_TEST: std::cell::Cell<bool> = const { std::cell::Cell::new(false) }; }

    fn mask(key: &Key, pl: &mut Vec<u8>) {
        match key.0.as_str() {
            "AuRg" => {
                // (per-save stamp, UUID, Logic's own anchor analysis of the take-2 file)
                pl[0x2a..0x32].fill(0);
                pl[2..4].fill(0);
                if let Some(u) = aurg_uuid_at(pl) {
                    pl[u..u + 16].fill(0);
                }
                let n = pl.len();
                if n > 0x39 {
                    pl[n - 0x39..n - 0x35].fill(0);
                }
            }
            "AuFl" if COMP_TEST.with(|c| c.get()) => {
                let c = pl.get(AUFL_COUNT).copied();
                pl.fill(0);
                if let Some(c) = c {
                    pl[AUFL_COUNT] = c;
                }
            }
            "AuFl" if pl.len() > 10 => {
                // (Logic's per-recording stamps after the name)
                let e = 10 + 2 * u16::from_le_bytes([pl[8], pl[9]]) as usize;
                for o in [e + 5, e + 7, e + 0x212, e + 0x213] {
                    if o < pl.len() {
                        pl[o] = 0;
                    }
                }
            }
            "Trak" if pl.len() >= 40 => {
                pl[24..40].fill(0);
                if pl.len() > 0x2b {
                    pl[0x2b] = 0; // (selection / record-enable state)
                }
            }
            "MSeq" if pl.len() > 0xda => {
                // (selection and edit counters)
                for o in [0x95, 0x99, 0xda] {
                    pl[o] = 0;
                }
            }
            "EvSq" => {
                for u in pl.chunks_mut(16) {
                    if u.len() == 16 {
                        u[15] &= 0x7f;
                    }
                }
            }
            _ => {}
        }
    }

    #[test]
    fn take_folder_as_logic_n58() {
        let dir = std::path::PathBuf::from(std::env::var("HOME").unwrap()).join("research-private/sample-files/N58-two-takes-recorded.logicx/Media/Audio Files");
        let Some(l) = sample("N58-two-takes-recorded") else { return };
        let lw = read(&l, 25.0);
        let mut takes = Vec::new();
        for (k, len) in [(1, 243325), (2, 246325)] {
            let name = format!("N58-two-takes-recorded_1 #0{k}.aif");
            let Ok(d) = std::fs::read(dir.join(&name)) else { return };
            let (frames, rate, channels, bits, data_at) = aiff_format(&d).unwrap();
            takes.push(TakeAudio { file_name: name, frames, rate, channels, bits, data_at, offset: 96000, length: len });
        }
        assert_eq!(lw.folders[0].takes.len(), 2);
        let nf = NewFolder { track_name: "Audio 1".into(), seq: (0x40000, 2), row: 0x5c, start: 34560, takes, ids: Some((0x640000, 0x680000)) };
        let Some((b, l, o, s)) = edited("N02-new-audio-track", "N58-two-takes-recorded", |p| p.take_recs.new = vec![nf.clone()]) else { return };
        assert!(s.left_out.is_empty(), "{:?}", s.left_out);
        let mut want = vec![k("EvSq", 0x40000, 2), k("Trak", 0x40000, 3), k("AuFl", 0, 1), k("AuFl", 0x40000, 1), k("AuRg", 0, 1), k("AuRg", 0x40000, 1)];
        for id in [0x200000, 0x240000, 0x680000] {
            want.extend([k("MSeq", id, 1), k("Trak", id, 1), k("EvSq", id, 1)]);
        }
        want.extend([k("MSeq", 0x640000, 1), k("Trak", 0x640000, 1), k("Trak", 0x640000, 2), k("Trak", 0x640000, 3), k("EvSq", 0x640000, 1)]);
        check(&b, &l, &o, &want, mask);
        assert_eq!(read(&o, 25.0).folders[0].takes.len(), 2);
    }

    #[test]
    fn folder_and_comp_read() {
        let Some(d) = sample("N58-two-takes-recorded") else { return };
        let f = read(&d, 25.0);
        assert_eq!(f.folders.len(), 1);
        let fo = &f.folders[0];
        assert_eq!((fo.id, fo.takes.len(), fo.comp.len()), (0x640000, 2, 0));
        let Some(d) = sample("N59-comp-second-half-take2") else { return };
        let c = &read(&d, 25.0).folders[0].comp;
        // lead-in from take 2 (lane 1), the first part from take 1 (lane 2), the rest take 2
        assert_eq!(c, &vec![Section { take: 0, start: 0, end: 720 }, Section { take: 1, start: 720, end: 4880 }, Section { take: 0, start: 4880, end: 9853 }]);
    }

    #[test]
    fn comp_as_logic_n59() {
        let Some(l) = sample("N59-comp-second-half-take2") else { return };
        let comp = read(&l, 25.0).folders[0].comp.clone();
        COMP_TEST.with(|c| c.set(true));
        let Some((b, l, o, s)) = edited("N58-two-takes-recorded", "N59-comp-second-half-take2", |p| p.take_recs.folders[0].comp = comp.clone()) else { return };
        assert!(s.left_out.is_empty(), "{:?}", s.left_out);
        let mut want = vec![k("EvSq", 0x640000, 1), k("MSeq", 0x640000, 1), k("AuFl", 0, 1), k("AuFl", 0x40000, 1)];
        want.extend([k("AuRg", 0, 1), k("AuRg", 0, 2), k("AuRg", 0x40000, 1), k("AuRg", 0x40000, 2), k("AuRg", 0x40000, 3)]);
        want.extend((1..=4).map(|n| k("Trak", 0x640000, n)));
        for id in [0x280000, 0x680000] {
            want.extend([k("MSeq", id, 1), k("Trak", id, 1), k("EvSq", id, 1)]);
        }
        check(&b, &l, &o, &want, mask);
        // and read back as written
        assert_eq!(read(&o, 25.0).folders[0].comp, comp);
    }
}
