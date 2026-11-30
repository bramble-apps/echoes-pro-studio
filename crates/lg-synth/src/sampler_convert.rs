//! Conversion of SoundFont2, DLS and Gigasampler files into Sampler instrument files.
//!
//! Like Logic's Sampler: a bank with several sounds becomes a `<name>.bk` folder with one
//! instrument file per preset; raw samples go into a `<name>.<ext>.Samples` folder named after
//! the format (`SoundFont Samples`, `DLS Samples`, `Gigasampler Samples`) next to the Sampler
//! Instruments folder. The DLS / Gigasampler RIFF structure is parsed here (no extra crates);
//! SoundFont2 is read through rustysynth.

use std::io;
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Format {
    Sf2,
    Dls,
    Gig,
}

impl Format {
    pub fn of(path: &Path) -> Option<Format> {
        match path.extension()?.to_string_lossy().to_ascii_lowercase().as_str() {
            "sf2" => Some(Format::Sf2),
            "dls" => Some(Format::Dls),
            "gig" => Some(Format::Gig),
            _ => None,
        }
    }
    /// The name in the Settings pop-up menu's format submenu.
    pub fn label(self) -> &'static str {
        match self {
            Format::Sf2 => "SoundFont2",
            Format::Dls => "DLS",
            Format::Gig => "Gigasampler",
        }
    }
    pub fn samples_folder(self) -> &'static str {
        match self {
            Format::Sf2 => "SoundFont Samples",
            Format::Dls => "DLS Samples",
            Format::Gig => "Gigasampler Samples",
        }
    }
    pub fn ext(self) -> &'static str {
        match self {
            Format::Sf2 => "sf2",
            Format::Dls => "dls",
            Format::Gig => "gig",
        }
    }
    pub fn from_label(l: &str) -> Option<Format> {
        [Format::Sf2, Format::Dls, Format::Gig].into_iter().find(|f| f.label() == l)
    }
}

/// One raw sample.
#[derive(Clone, Debug, Default)]
pub struct Wave {
    pub name: String,
    pub rate: u32,
    pub bits: u16,
    pub ch: Vec<Vec<f32>>,
}

#[derive(Clone, Debug)]
pub struct Region {
    pub lokey: u8,
    pub hikey: u8,
    pub lovel: u8,
    pub hivel: u8,
    pub root: u8,
    pub tune_cents: f32,
    pub vol_db: f32,
    /// -100 .. 100
    pub pan: f32,
    /// 0 none, 1 continuous, 2 until note off
    pub loop_mode: u8,
    pub loop_start: u32,
    pub loop_end: u32,
    pub wave: usize,
    pub release_trigger: bool,
    pub group: i32,
    /// delay, attack, hold, decay, sustain (percent), release
    pub eg: [Option<f32>; 6],
    pub cutoff: Option<(f32, f32)>,
    pub seq: Option<(u32, u32)>,
}

impl Region {
    fn new(wave: usize) -> Region {
        Region { lokey: 0, hikey: 127, lovel: 1, hivel: 127, root: 60, tune_cents: 0.0, vol_db: 0.0, pan: 0.0, loop_mode: 0, loop_start: 0, loop_end: 0, wave, release_trigger: false, group: 0, eg: [None; 6], cutoff: None, seq: None }
    }
}

#[derive(Clone, Debug)]
pub struct Preset {
    pub name: String,
    pub bank: i32,
    pub program: i32,
    pub regions: Vec<Region>,
}

#[derive(Clone, Debug, Default)]
pub struct Bank {
    pub waves: Vec<Wave>,
    pub presets: Vec<Preset>,
}

pub fn read_bank(path: &Path) -> io::Result<Bank> {
    match Format::of(path) {
        Some(Format::Sf2) => read_sf2(path),
        Some(f) => {
            let len = std::fs::metadata(path)?.len();
            if len > 1_800_000_000 {
                return Err(bad("file is too large to convert in memory"));
            }
            parse_dls(&std::fs::read(path)?, f == Format::Gig)
        }
        None => Err(bad("not a SoundFont2, DLS or Gigasampler file")),
    }
}

fn bad(m: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, m.to_string())
}

// ---------------------------------------------------------------------------------------------
// SoundFont 2

fn read_sf2(path: &Path) -> io::Result<Bank> {
    let mut f = io::BufReader::new(std::fs::File::open(path)?);
    let sf = rustysynth::SoundFont::new(&mut f).map_err(|e| bad(&format!("{e:?}")))?;
    let headers = sf.get_sample_headers();
    let data = sf.get_wave_data();
    let mut wave_of: std::collections::HashMap<usize, usize> = Default::default();
    let mut waves: Vec<Wave> = Vec::new();
    let mut presets = Vec::new();
    for p in sf.get_presets() {
        let mut regions = Vec::new();
        for pr in p.get_regions() {
            let Some(inst) = sf.get_instruments().get(pr.get_instrument_id()) else { continue };
            for ir in inst.get_regions() {
                let lokey = ir.get_key_range_start().max(pr.get_key_range_start());
                let hikey = ir.get_key_range_end().min(pr.get_key_range_end());
                let lovel = ir.get_velocity_range_start().max(pr.get_velocity_range_start());
                let hivel = ir.get_velocity_range_end().min(pr.get_velocity_range_end());
                let sid = ir.get_sample_id();
                if lokey > hikey || lovel > hivel || sid >= headers.len() {
                    continue;
                }
                let sh = &headers[sid];
                let wi = *wave_of.entry(sid).or_insert_with(|| {
                    let s = (sh.get_start().max(0) as usize).min(data.len());
                    let e = (sh.get_end().max(0) as usize).min(data.len()).max(s);
                    waves.push(Wave { name: sh.get_name().to_string(), rate: sh.get_sample_rate().max(1) as u32, bits: 16, ch: vec![data[s..e].iter().map(|&v| v as f32 / 32768.0).collect()] });
                    waves.len() - 1
                });
                let mut r = Region::new(wi);
                r.lokey = lokey.clamp(0, 127) as u8;
                r.hikey = hikey.clamp(0, 127) as u8;
                r.lovel = lovel.clamp(1, 127) as u8;
                r.hivel = hivel.clamp(1, 127) as u8;
                r.root = ir.get_root_key().clamp(0, 127) as u8;
                r.tune_cents = ((ir.get_coarse_tune() + pr.get_coarse_tune()) * 100 + ir.get_fine_tune() + pr.get_fine_tune()) as f32;
                r.vol_db = -0.4 * (ir.get_initial_attenuation() + pr.get_initial_attenuation());
                r.pan = ((ir.get_pan() + pr.get_pan()) * 2.0).clamp(-100.0, 100.0);
                let base = sh.get_start();
                r.loop_start = (ir.get_sample_start_loop() - base).max(0) as u32;
                r.loop_end = (ir.get_sample_end_loop() - base).max(0) as u32;
                r.loop_mode = match ir.get_sample_modes() {
                    rustysynth::LoopMode::Continuous => 1,
                    rustysynth::LoopMode::LoopUntilNoteOff => 2,
                    _ => 0,
                };
                let sus_db = (ir.get_sustain_volume_envelope() + pr.get_sustain_volume_envelope()).clamp(0.0, 144.0);
                r.eg = [
                    Some(ir.get_delay_volume_envelope() * pr.get_delay_volume_envelope()),
                    Some(ir.get_attack_volume_envelope() * pr.get_attack_volume_envelope()),
                    Some(ir.get_hold_volume_envelope() * pr.get_hold_volume_envelope()),
                    Some(ir.get_decay_volume_envelope() * pr.get_decay_volume_envelope()),
                    Some(100.0 * 10f32.powf(-sus_db / 20.0)),
                    Some(ir.get_release_volume_envelope() * pr.get_release_volume_envelope()),
                ];
                let fc = ir.get_initial_filter_cutoff_frequency() * pr.get_initial_filter_cutoff_frequency() / 8.176;
                if fc < 18000.0 {
                    r.cutoff = Some((fc, ir.get_initial_filter_q() + pr.get_initial_filter_q()));
                }
                r.group = ir.get_exclusive_class();
                regions.push(r);
            }
        }
        presets.push(Preset { name: p.get_name().to_string(), bank: p.get_bank_number(), program: p.get_patch_number(), regions });
    }
    Ok(Bank { waves, presets })
}

// ---------------------------------------------------------------------------------------------
// RIFF helpers

struct Chunk<'a> {
    id: [u8; 4],
    /// For RIFF / LIST: the form type, and `data` starts after it.
    list: Option<[u8; 4]>,
    data: &'a [u8],
    /// Offset of the chunk header inside its parent's data.
    off: usize,
}

fn u16le(b: &[u8], o: usize) -> u16 {
    b.get(o..o + 2).map(|s| u16::from_le_bytes([s[0], s[1]])).unwrap_or(0)
}
fn u32le(b: &[u8], o: usize) -> u32 {
    b.get(o..o + 4).map(|s| u32::from_le_bytes([s[0], s[1], s[2], s[3]])).unwrap_or(0)
}

fn chunks(b: &[u8]) -> Vec<Chunk<'_>> {
    let mut out = Vec::new();
    let mut pos = 0usize;
    while pos + 8 <= b.len() {
        let id = [b[pos], b[pos + 1], b[pos + 2], b[pos + 3]];
        let size = u32le(b, pos + 4) as usize;
        let end = (pos + 8).saturating_add(size).min(b.len());
        let body = &b[pos + 8..end];
        let (list, data) = if (&id == b"RIFF" || &id == b"LIST") && body.len() >= 4 { (Some([body[0], body[1], body[2], body[3]]), &body[4..]) } else { (None, body) };
        out.push(Chunk { id, list, data, off: pos });
        pos = end + (size & 1);
    }
    out
}

fn find<'a, 'b>(cs: &'b [Chunk<'a>], id: &[u8; 4]) -> Option<&'b Chunk<'a>> {
    cs.iter().find(|c| &c.id == id && c.list.is_none())
}

fn lists<'a, 'b>(cs: &'b [Chunk<'a>], ty: &'b [u8; 4]) -> impl Iterator<Item = &'b Chunk<'a>> {
    cs.iter().filter(move |c| c.list.as_ref() == Some(ty))
}

fn info_name(cs: &[Chunk]) -> Option<String> {
    let info = lists(cs, b"INFO").next()?;
    let ic = chunks(info.data);
    let n = find(&ic, b"INAM")?;
    let s: String = String::from_utf8_lossy(n.data).trim_matches(char::from(0)).trim().to_string();
    (!s.is_empty()).then_some(s)
}

// ---------------------------------------------------------------------------------------------
// DLS and Gigasampler

#[derive(Clone, Copy, Debug)]
struct WSmp {
    unity: u8,
    fine: f32,
    gain_db: f32,
    lp: Option<(u32, u32)>,
}

fn parse_wsmp(d: &[u8]) -> Option<WSmp> {
    if d.len() < 20 {
        return None;
    }
    let cb = u32le(d, 0) as usize;
    let nloops = u32le(d, 16);
    let lp = (nloops > 0).then(|| (u32le(d, cb + 8), u32le(d, cb + 12))).filter(|l| l.1 > 1);
    Some(WSmp { unity: u16le(d, 4).min(127) as u8, fine: u16le(d, 6) as i16 as f32, gain_db: u32le(d, 8) as i32 as f32 / 655_360.0, lp })
}

fn parse_smpl(d: &[u8]) -> Option<WSmp> {
    if d.len() < 36 {
        return None;
    }
    let frac = u32le(d, 16) as f64 / 4_294_967_296.0 * 100.0;
    let n = u32le(d, 28);
    let lp = (n > 0 && d.len() >= 60).then(|| (u32le(d, 44), u32le(d, 48) + 1 - u32le(d, 44).min(u32le(d, 48) + 1))).filter(|l| l.1 > 1);
    Some(WSmp { unity: u32le(d, 12).min(127) as u8, fine: frac as f32, gain_db: 0.0, lp })
}

fn parse_wave(d: &[u8], idx: usize) -> Option<(Wave, Option<WSmp>)> {
    let cs = chunks(d);
    let fmt = find(&cs, b"fmt ")?.data;
    let data = find(&cs, b"data")?.data;
    let tag = u16le(fmt, 0);
    let chans = u16le(fmt, 2) as usize;
    let rate = u32le(fmt, 4);
    let bits = u16le(fmt, 14);
    if chans == 0 || chans > 2 || rate == 0 {
        return None;
    }
    let bytes = (bits / 8) as usize;
    if bytes == 0 || bytes > 4 || !(tag == 1 || tag == 3 || tag == 0xFFFE) {
        return None;
    }
    let frames = data.len() / (bytes * chans);
    let mut ch = vec![Vec::with_capacity(frames); chans];
    for f in 0..frames {
        for (c, out) in ch.iter_mut().enumerate() {
            let o = (f * chans + c) * bytes;
            let v = match (tag, bytes) {
                (_, 1) => (data[o] as f32 - 128.0) / 128.0,
                (3, 4) => f32::from_le_bytes([data[o], data[o + 1], data[o + 2], data[o + 3]]),
                (_, 2) => i16::from_le_bytes([data[o], data[o + 1]]) as f32 / 32768.0,
                (_, 3) => (((data[o] as i32) << 8 | (data[o + 1] as i32) << 16 | (data[o + 2] as i32) << 24) >> 8) as f32 / 8_388_608.0,
                _ => i32::from_le_bytes([data[o], data[o + 1], data[o + 2], data[o + 3]]) as f32 / 2_147_483_648.0,
            };
            out.push(v);
        }
    }
    let name = info_name(&cs).unwrap_or_else(|| format!("Sample {}", idx + 1));
    let ws = find(&cs, b"wsmp").and_then(|c| parse_wsmp(c.data)).or_else(|| find(&cs, b"smpl").and_then(|c| parse_smpl(c.data)));
    Some((Wave { name, rate, bits: if bits == 8 { 16 } else { bits.min(24) }, ch }, ws))
}

/// DLS articulation connections: (destination, scale) with no source / control.
fn articulation(cs: &[Chunk]) -> Vec<(u16, i32)> {
    let mut out = Vec::new();
    for l in cs.iter().filter(|c| c.list.is_some_and(|t| &t == b"lart" || &t == b"lar2")) {
        for a in chunks(l.data).iter().filter(|c| &c.id == b"art1" || &c.id == b"art2") {
            let n = u32le(a.data, 4) as usize;
            let cb = u32le(a.data, 0) as usize;
            for i in 0..n {
                let o = cb + i * 12;
                if a.data.len() < o + 12 {
                    break;
                }
                let (src, ctl, dst, tr) = (u16le(a.data, o), u16le(a.data, o + 2), u16le(a.data, o + 4), u16le(a.data, o + 6));
                if src == 0 && ctl == 0 && tr == 0 {
                    out.push((dst, u32le(a.data, o + 8) as i32));
                }
            }
        }
    }
    out
}

fn tc_to_s(scale: i32) -> f32 {
    if scale <= i32::MIN + 1 {
        return 0.0;
    }
    2f32.powf(scale as f32 / 65536.0 / 1200.0)
}

fn apply_art(r: &mut Region, conns: &[(u16, i32)]) {
    for &(dst, sc) in conns {
        match dst {
            0x205 => r.eg[0] = Some(tc_to_s(sc)),
            0x206 => r.eg[1] = Some(tc_to_s(sc)),
            0x208 => r.eg[2] = Some(tc_to_s(sc)),
            0x207 => r.eg[3] = Some(tc_to_s(sc)),
            0x20a => r.eg[4] = Some((sc as f32 / 65536.0 / 10.0).clamp(0.0, 100.0)),
            0x209 => r.eg[5] = Some(tc_to_s(sc)),
            0x004 => r.pan = (sc as f32 / 65536.0 / 10.0 * 2.0).clamp(-100.0, 100.0),
            0x500 => {
                let hz = 440.0 * 2f32.powf((sc as f32 / 65536.0 - 6900.0) / 1200.0);
                if hz < 18000.0 {
                    r.cutoff = Some((hz, 0.0));
                }
            }
            _ => {}
        }
    }
}

fn set_wsmp(r: &mut Region, ws: Option<WSmp>) {
    if let Some(w) = ws {
        r.root = w.unity;
        r.tune_cents = w.fine;
        r.vol_db = w.gain_db;
        if let Some((s, l)) = w.lp {
            r.loop_mode = 1;
            r.loop_start = s;
            r.loop_end = s + l - 1;
        }
    }
}

pub fn parse_dls(b: &[u8], gig: bool) -> io::Result<Bank> {
    let top = chunks(b);
    let root = top.iter().find(|c| &c.id == b"RIFF" && c.list.is_some_and(|t| &t == b"DLS ")).ok_or_else(|| bad("not a DLS / Gigasampler file"))?;
    let cs = chunks(root.data);
    // the wave pool, with each wave's offset
    let mut waves = Vec::new();
    let mut wsmps: Vec<Option<WSmp>> = Vec::new();
    let mut offsets: Vec<usize> = Vec::new();
    if let Some(pool) = lists(&cs, b"wvpl").next() {
        for (i, w) in chunks(pool.data).iter().filter(|c| c.list.is_some_and(|t| &t == b"wave")).enumerate() {
            offsets.push(w.off);
            match parse_wave(w.data, i) {
                Some((wave, ws)) => {
                    waves.push(wave);
                    wsmps.push(ws);
                }
                None => {
                    waves.push(Wave { name: format!("Sample {}", i + 1), rate: 44100, bits: 16, ch: vec![] });
                    wsmps.push(None);
                }
            }
        }
    }
    let table: Vec<usize> = find(&cs, b"ptbl")
        .map(|p| {
            let cb = u32le(p.data, 0) as usize;
            let n = u32le(p.data, 4) as usize;
            (0..n).filter_map(|i| (p.data.len() >= cb + i * 4 + 4).then(|| u32le(p.data, cb + i * 4) as usize)).collect()
        })
        .unwrap_or_default();
    let pool_index = |link: u32| -> Option<usize> {
        if link == u32::MAX {
            return None;
        }
        let i = if gig || table.is_empty() { link as usize } else { offsets.iter().position(|&o| Some(&o) == table.get(link as usize))? };
        (i < waves.len() && !waves[i].ch.is_empty()).then_some(i)
    };
    let mut presets = Vec::new();
    for lins in lists(&cs, b"lins") {
        for (n, ins) in chunks(lins.data).iter().filter(|c| c.list.is_some_and(|t| &t == b"ins ")).enumerate() {
            let ic = chunks(ins.data);
            let (bank, program) = find(&ic, b"insh").map(|h| (u32le(h.data, 4) as i32, u32le(h.data, 8) as i32)).unwrap_or((0, n as i32));
            let name = info_name(&ic).unwrap_or_else(|| format!("Instrument {}", n + 1));
            let ins_art = articulation(&ic);
            let mut regions = Vec::new();
            for lrgn in lists(&ic, b"lrgn") {
                for rg in chunks(lrgn.data).iter().filter(|c| c.list.is_some_and(|t| &t == b"rgn " || &t == b"rgn2")) {
                    let rc = chunks(rg.data);
                    let Some(h) = find(&rc, b"rgnh") else { continue };
                    let (klo, khi) = (u16le(h.data, 0).min(127) as u8, u16le(h.data, 2).min(127) as u8);
                    let (mut vlo, mut vhi) = (u16le(h.data, 4).min(127) as u8, u16le(h.data, 6).min(127) as u8);
                    if vhi == 0 {
                        vlo = 1;
                        vhi = 127;
                    }
                    let group = u16le(h.data, 10) as i32;
                    let reg_ws = find(&rc, b"wsmp").and_then(|c| parse_wsmp(c.data));
                    let reg_art = articulation(&rc);
                    if !gig {
                        let Some(link) = find(&rc, b"wlnk").map(|l| u32le(l.data, 8)) else { continue };
                        let Some(wi) = pool_index(link) else { continue };
                        let mut r = Region::new(wi);
                        r.lokey = klo;
                        r.hikey = khi;
                        r.lovel = vlo.max(1);
                        r.hivel = vhi;
                        r.group = group;
                        set_wsmp(&mut r, wsmps[wi]);
                        set_wsmp(&mut r, reg_ws);
                        apply_art(&mut r, &ins_art);
                        apply_art(&mut r, &reg_art);
                        regions.push(r);
                    } else {
                        gig_region(&rc, (klo, khi), group, &pool_index, &wsmps, &mut regions);
                    }
                }
            }
            if !regions.is_empty() || !gig {
                presets.push(Preset { name, bank, program, regions });
            }
        }
    }
    presets.retain(|p| !p.regions.is_empty());
    if presets.is_empty() {
        return Err(bad("no playable instruments found"));
    }
    Ok(Bank { waves, presets })
}

/// A Gigasampler region: its dimension regions become zones (velocity splits, layers, release
/// triggers and round robin are honoured; other dimensions use their first zone).
fn gig_region(rc: &[Chunk], keys: (u8, u8), group: i32, pool_index: &dyn Fn(u32) -> Option<usize>, wsmps: &[Option<WSmp>], out: &mut Vec<Region>) {
    let Some(lnk) = find(rc, b"3lnk") else { return };
    let d = lnk.data;
    let count = u32le(d, 0) as usize;
    // 5 dimension definitions of 8 bytes: type, bits, ...
    let mut dims: Vec<(u8, u32, u32)> = Vec::new(); // (type, bits, shift)
    let mut shift = 0;
    for i in 0..5 {
        let (t, bits) = (d.get(4 + i * 8).copied().unwrap_or(0), d.get(5 + i * 8).copied().unwrap_or(0) as u32);
        if t != 0 && bits > 0 {
            dims.push((t, bits, shift));
            shift += bits;
        }
    }
    let total = (1usize << shift).min(256);
    let n = count.min(total).max(1);
    // per-dimension-region wsmp from the 3ewl lists
    let ewl: Vec<Option<WSmp>> = lists(rc, b"3prg").next().map(|p| chunks(p.data).iter().filter(|c| c.list.is_some_and(|t| &t == b"3ewl")).map(|e| find(&chunks(e.data), b"wsmp").and_then(|w| parse_wsmp(w.data))).collect()).unwrap_or_default();
    for di in 0..n {
        let zone_of = |ty: u8| dims.iter().find(|x| x.0 == ty).map(|&(_, bits, sh)| ((di >> sh) as u32 & ((1 << bits) - 1), 1u32 << bits));
        // dimension regions that use a zone > 0 of the dimensions we do not honour are skipped
        let other = dims.iter().any(|&(t, bits, sh)| !matches!(t, 0x81 | 0x82 | 0x84 | 0x86) && (di >> sh) & ((1 << bits) - 1) != 0);
        if other {
            continue;
        }
        if d.len() < 44 + di * 4 + 4 {
            continue;
        }
        let link = u32le(d, 44 + di * 4);
        let Some(wi) = pool_index(link) else { continue };
        let mut r = Region::new(wi);
        r.lokey = keys.0;
        r.hikey = keys.1;
        r.group = group;
        if let Some((z, nz)) = zone_of(0x82) {
            r.lovel = ((z * 128 / nz) as u8).max(1);
            r.hivel = (((z + 1) * 128 / nz) - 1).min(127) as u8;
        }
        if let Some((z, _)) = zone_of(0x84) {
            r.release_trigger = z == 1;
        }
        if let Some((z, nz)) = zone_of(0x86) {
            r.seq = Some((nz, z + 1));
        }
        set_wsmp(&mut r, wsmps[wi]);
        set_wsmp(&mut r, ewl.get(di).copied().flatten());
        out.push(r);
    }
}

// ---------------------------------------------------------------------------------------------
// Writing

fn write_wav(path: &Path, w: &Wave) -> io::Result<()> {
    use std::io::Write;
    let chans = w.ch.len().max(1);
    let n = w.ch.iter().map(|c| c.len()).min().unwrap_or(0);
    let bytes = if w.bits > 16 { 3 } else { 2 };
    let data_len = (n * chans * bytes) as u32;
    let mut out = Vec::with_capacity(44 + data_len as usize);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36 + data_len).to_le_bytes());
    out.extend_from_slice(b"WAVEfmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&(chans as u16).to_le_bytes());
    out.extend_from_slice(&w.rate.to_le_bytes());
    out.extend_from_slice(&(w.rate * (chans * bytes) as u32).to_le_bytes());
    out.extend_from_slice(&((chans * bytes) as u16).to_le_bytes());
    out.extend_from_slice(&((bytes * 8) as u16).to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data_len.to_le_bytes());
    for i in 0..n {
        for c in &w.ch {
            if bytes == 2 {
                out.extend_from_slice(&((c[i].clamp(-1.0, 1.0) * 32768.0).round().clamp(-32768.0, 32767.0) as i16).to_le_bytes());
            } else {
                out.extend_from_slice(&((c[i].clamp(-1.0, 1.0) * 8_388_608.0).round().clamp(-8_388_608.0, 8_388_607.0) as i32).to_le_bytes()[..3]);
            }
        }
    }
    std::fs::File::create(path)?.write_all(&out)
}

pub fn sanitize(name: &str) -> String {
    let s: String = name.chars().map(|c| if c.is_control() || "/\\:*?\"<>|=".contains(c) { '-' } else { c }).collect();
    let s = s.trim().trim_matches('.').to_string();
    if s.is_empty() {
        "Untitled".into()
    } else {
        s
    }
}

/// A path from directory `from` to `to` (both absolute) with `..` steps.
fn relative(from: &Path, to: &Path) -> String {
    let a: Vec<_> = from.components().collect();
    let b: Vec<_> = to.components().collect();
    let common = a.iter().zip(&b).take_while(|(x, y)| x == y).count();
    let mut parts: Vec<String> = vec!["..".into(); a.len() - common];
    parts.extend(b[common..].iter().map(|c| c.as_os_str().to_string_lossy().into_owned()));
    parts.join("/")
}

fn region_sfz(r: &Region, file: &str, preset_has_group: bool) -> String {
    let mut s = format!("<region> sample={file} lokey={} hikey={} lovel={} hivel={} pitch_keycenter={}", r.lokey, r.hikey, r.lovel, r.hivel, r.root);
    if r.tune_cents != 0.0 {
        s += &format!(" tune={:.0}", r.tune_cents);
    }
    if r.vol_db != 0.0 {
        s += &format!(" volume={:.2}", r.vol_db);
    }
    if r.pan != 0.0 {
        s += &format!(" pan={:.1}", r.pan);
    }
    match r.loop_mode {
        1 => s += &format!(" loop_mode=loop_continuous loop_start={} loop_end={}", r.loop_start, r.loop_end),
        2 => s += &format!(" loop_mode=loop_sustain loop_start={} loop_end={}", r.loop_start, r.loop_end),
        _ => s += " loop_mode=no_loop",
    }
    for (k, v) in ["ampeg_delay", "ampeg_attack", "ampeg_hold", "ampeg_decay", "ampeg_sustain", "ampeg_release"].iter().zip(r.eg) {
        if let Some(v) = v {
            s += &format!(" {k}={v:.4}");
        }
    }
    if let Some((fc, q)) = r.cutoff {
        s += &format!(" fil_type=lpf_2p cutoff={fc:.1} resonance={q:.1}");
    }
    if r.release_trigger {
        s += " trigger=release";
    }
    if let Some((len, pos)) = r.seq {
        s += &format!(" seq_length={len} seq_position={pos}");
    }
    if preset_has_group && r.group > 0 {
        s += &format!(" group={0} off_by={0}", r.group);
    }
    s + "\n"
}

#[derive(Debug, Default)]
pub struct Converted {
    pub instruments: Vec<PathBuf>,
    /// The `.bk` folder when the file holds more than one sound.
    pub bank_dir: Option<PathBuf>,
    pub samples_dir: PathBuf,
}

/// Header line of every converted instrument (the Settings menu sorts them by format).
const MARK: &str = "// Bramble converted: ";

/// The format a converted instrument file came from.
pub fn converted_format(sfz: &Path) -> Option<Format> {
    use std::io::Read;
    let mut buf = [0u8; 96];
    let n = std::fs::File::open(sfz).ok()?.read(&mut buf).ok()?;
    let head = String::from_utf8_lossy(&buf[..n]);
    let rest = head.lines().next()?.strip_prefix(MARK)?;
    Format::from_label(rest.split(" from ").next()?.trim())
}

/// Where `convert_file` puts the instruments of `src`.
fn target_base(src: &Path, inst_root: &Path) -> PathBuf {
    src.parent().filter(|p| p.starts_with(inst_root)).map(Path::to_path_buf).unwrap_or_else(|| inst_root.to_path_buf())
}

/// True when `src` already has its converted instrument(s).
pub fn is_converted(src: &Path, inst_root: &Path) -> bool {
    let Some(stem) = src.file_stem().map(|s| sanitize(&s.to_string_lossy())) else { return false };
    let base = target_base(src, inst_root);
    base.join(format!("{stem}.bk")).is_dir() || base.join(format!("{stem}.sfz")).is_file()
}

/// Converts a SoundFont2 / DLS / Gigasampler file into Sampler instruments: one `.sfz` for a
/// single sound, a `.bk` folder with one per sound for a bank. Raw samples are written to
/// `<music_root>/<format> Samples/<file>.<ext>.Samples/`.
pub fn convert_file(src: &Path, inst_root: &Path, music_root: &Path) -> io::Result<Converted> {
    let fmt = Format::of(src).ok_or_else(|| bad("unknown format"))?;
    let bank = read_bank(src)?;
    let stem = sanitize(&src.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default());
    let file_name = src.file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let base = target_base(src, inst_root);
    let multi = bank.presets.len() > 1;
    let out_dir = if multi { base.join(format!("{stem}.bk")) } else { base.clone() };
    let samples_dir = music_root.join(fmt.samples_folder()).join(format!("{stem}.{}.Samples", fmt.ext()));
    std::fs::create_dir_all(&out_dir)?;
    std::fs::create_dir_all(&samples_dir)?;
    let rel = relative(&out_dir, &samples_dir);
    // only the samples a sound uses
    let mut files: Vec<Option<String>> = vec![None; bank.waves.len()];
    for p in &bank.presets {
        for r in &p.regions {
            if files[r.wave].is_none() {
                let w = &bank.waves[r.wave];
                let name = format!("{:03} {}.wav", r.wave + 1, sanitize(&w.name));
                write_wav(&samples_dir.join(&name), w)?;
                files[r.wave] = Some(format!("{rel}/{name}"));
            }
        }
    }
    let mut res = Converted { samples_dir, ..Default::default() };
    let mut used: std::collections::HashSet<String> = Default::default();
    for (i, p) in bank.presets.iter().enumerate() {
        let mut name = if multi { sanitize(&p.name) } else { stem.clone() };
        if !used.insert(name.to_lowercase()) {
            name = format!("{name} ({}-{})", p.bank, p.program);
            if !used.insert(name.to_lowercase()) {
                name = format!("{name} {}", i + 1);
                used.insert(name.to_lowercase());
            }
        }
        let mut s = format!("{MARK}{} from {file_name}\n// name: {}\n<control>\n", fmt.label(), name);
        let grouped = p.regions.iter().any(|r| r.group > 0);
        s += &format!("\n<group> group_label={}\n", name);
        for r in &p.regions {
            s += &region_sfz(r, files[r.wave].as_deref().unwrap_or(""), grouped);
        }
        let path = out_dir.join(format!("{name}.sfz"));
        std::fs::write(&path, s)?;
        res.instruments.push(path);
    }
    if multi {
        res.bank_dir = Some(out_dir);
    }
    Ok(res)
}

/// Converts every unconverted SoundFont2 / DLS / Gigasampler file below `inst_root`.
pub fn convert_pending(inst_root: &Path, music_root: &Path) -> Vec<(PathBuf, io::Result<Converted>)> {
    let mut out = Vec::new();
    let mut stack = vec![inst_root.to_path_buf()];
    while let Some(d) = stack.pop() {
        for e in std::fs::read_dir(&d).into_iter().flatten().flatten() {
            let p = e.path();
            if p.is_dir() {
                stack.push(p);
            } else if Format::of(&p).is_some() && !is_converted(&p, inst_root) {
                let r = convert_file(&p, inst_root, music_root);
                out.push((p, r));
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chunk(id: &[u8; 4], body: &[u8]) -> Vec<u8> {
        let mut v = id.to_vec();
        v.extend_from_slice(&(body.len() as u32).to_le_bytes());
        v.extend_from_slice(body);
        if body.len() % 2 == 1 {
            v.push(0);
        }
        v
    }
    fn list(ty: &[u8; 4], parts: &[Vec<u8>]) -> Vec<u8> {
        let mut body = ty.to_vec();
        for p in parts {
            body.extend_from_slice(p);
        }
        chunk(b"LIST", &body)
    }
    fn wave(unity: u16, loop_: Option<(u32, u32)>, n: usize) -> Vec<u8> {
        let mut fmt = vec![];
        fmt.extend_from_slice(&1u16.to_le_bytes());
        fmt.extend_from_slice(&1u16.to_le_bytes());
        fmt.extend_from_slice(&22050u32.to_le_bytes());
        fmt.extend_from_slice(&44100u32.to_le_bytes());
        fmt.extend_from_slice(&2u16.to_le_bytes());
        fmt.extend_from_slice(&16u16.to_le_bytes());
        let mut pcm = vec![];
        for i in 0..n {
            pcm.extend_from_slice(&(((i as f32 * 0.1).sin() * 10000.0) as i16).to_le_bytes());
        }
        let mut ws = vec![];
        ws.extend_from_slice(&20u32.to_le_bytes());
        ws.extend_from_slice(&unity.to_le_bytes());
        ws.extend_from_slice(&0i16.to_le_bytes());
        ws.extend_from_slice(&0i32.to_le_bytes());
        ws.extend_from_slice(&0u32.to_le_bytes());
        ws.extend_from_slice(&(loop_.is_some() as u32).to_le_bytes());
        if let Some((s, l)) = loop_ {
            ws.extend_from_slice(&16u32.to_le_bytes());
            ws.extend_from_slice(&0u32.to_le_bytes());
            ws.extend_from_slice(&s.to_le_bytes());
            ws.extend_from_slice(&l.to_le_bytes());
        }
        list(b"wave", &[chunk(b"fmt ", &fmt), chunk(b"data", &pcm), chunk(b"wsmp", &ws)])
    }
    fn rgnh(k: (u16, u16), v: (u16, u16)) -> Vec<u8> {
        let mut h = vec![];
        for x in [k.0, k.1, v.0, v.1, 0, 0] {
            h.extend_from_slice(&x.to_le_bytes());
        }
        chunk(b"rgnh", &h)
    }
    fn ins_chunk(name: &str, regions: Vec<Vec<u8>>, prog: u32) -> Vec<u8> {
        let mut h = vec![];
        h.extend_from_slice(&(regions.len() as u32).to_le_bytes());
        h.extend_from_slice(&0u32.to_le_bytes());
        h.extend_from_slice(&prog.to_le_bytes());
        let mut nm = name.as_bytes().to_vec();
        nm.push(0);
        list(b"ins ", &[chunk(b"insh", &h), list(b"lrgn", &regions), list(b"INFO", &[chunk(b"INAM", &nm)])])
    }
    fn dls_file(gig: bool) -> Vec<u8> {
        let waves = [wave(60, Some((100, 200)), 400), wave(64, None, 300)];
        let mut pool_body = b"wvpl".to_vec();
        let mut offs = vec![];
        for w in &waves {
            offs.push((pool_body.len() - 4) as u32);
            pool_body.extend_from_slice(w);
        }
        let wvpl = chunk(b"LIST", &pool_body);
        let mut ptbl = vec![];
        ptbl.extend_from_slice(&8u32.to_le_bytes());
        ptbl.extend_from_slice(&2u32.to_le_bytes());
        for o in &offs {
            ptbl.extend_from_slice(&o.to_le_bytes());
        }
        let wlnk = |i: u32| {
            let mut l = vec![];
            l.extend_from_slice(&0u16.to_le_bytes());
            l.extend_from_slice(&0u16.to_le_bytes());
            l.extend_from_slice(&1u32.to_le_bytes());
            l.extend_from_slice(&i.to_le_bytes());
            chunk(b"wlnk", &l)
        };
        let gig_rgn = |k: (u16, u16), idx: [u32; 2]| {
            // 3lnk: 2 dimension regions, one velocity dimension of 1 bit
            let mut d = vec![];
            d.extend_from_slice(&2u32.to_le_bytes());
            d.extend_from_slice(&[0x82, 1, 0, 1, 0, 0, 0, 0]);
            d.extend_from_slice(&[0; 32]);
            for i in idx {
                d.extend_from_slice(&i.to_le_bytes());
            }
            list(b"rgn ", &[rgnh(k, (0, 127)), chunk(b"3lnk", &d)])
        };
        let (a, b) = if gig {
            (ins_chunk("Piano", vec![gig_rgn((0, 59), [0, 1]), gig_rgn((60, 127), [1, 0])], 0), ins_chunk("Pad", vec![gig_rgn((0, 127), [1, 1])], 1))
        } else {
            (ins_chunk("Piano", vec![list(b"rgn ", &[rgnh((0, 59), (0, 0)), wlnk(0)]), list(b"rgn ", &[rgnh((60, 127), (0, 0)), wlnk(1)])], 0), ins_chunk("Pad", vec![list(b"rgn ", &[rgnh((0, 127), (0, 0)), wlnk(1)])], 1))
        };
        let lins = list(b"lins", &[a, b]);
        let mut body = b"DLS ".to_vec();
        body.extend_from_slice(&chunk(b"ptbl", &ptbl));
        body.extend_from_slice(&lins);
        body.extend_from_slice(&wvpl);
        chunk(b"RIFF", &body)
    }

    #[test]
    fn dls_parses_instruments_and_samples() {
        let bank = parse_dls(&dls_file(false), false).unwrap();
        assert_eq!(bank.presets.len(), 2);
        assert_eq!(bank.presets[0].name, "Piano");
        assert_eq!(bank.presets[0].regions.len(), 2);
        assert_eq!(bank.presets[0].regions[1].lokey, 60);
        assert_eq!(bank.presets[0].regions[1].root, 64);
        assert_eq!(bank.presets[0].regions[0].loop_mode, 1);
        assert_eq!(bank.presets[0].regions[0].loop_end, 299);
        assert_eq!(bank.waves[0].ch[0].len(), 400);
    }

    #[test]
    fn gig_dimension_regions_become_velocity_zones() {
        let bank = parse_dls(&dls_file(true), true).unwrap();
        let piano = &bank.presets[0];
        assert_eq!(piano.regions.len(), 4, "two regions x two velocity zones");
        assert_eq!((piano.regions[0].lovel, piano.regions[0].hivel), (1, 63));
        assert_eq!((piano.regions[1].lovel, piano.regions[1].hivel), (64, 127));
        assert_eq!(piano.regions[0].wave, 0);
        assert_eq!(piano.regions[1].wave, 1);
    }

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("bs-conv-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn bank_becomes_bk_folder_with_samples_folder() {
        let root = tmp("dls");
        let inst = root.join("Sampler Instruments");
        std::fs::create_dir_all(inst.join("E-MU")).unwrap();
        let src = inst.join("E-MU").join("Vintage Drums.dls");
        std::fs::write(&src, dls_file(false)).unwrap();
        assert!(!is_converted(&src, &inst));
        let r = convert_pending(&inst, &root);
        assert_eq!(r.len(), 1);
        let c = r[0].1.as_ref().unwrap();
        assert_eq!(c.bank_dir.as_deref(), Some(inst.join("E-MU/Vintage Drums.bk").as_path()));
        assert_eq!(c.instruments.len(), 2);
        assert!(root.join("DLS Samples/Vintage Drums.dls.Samples").is_dir());
        assert!(is_converted(&src, &inst));
        assert_eq!(converted_format(&c.instruments[0]), Some(Format::Dls));
        // the written instrument loads in the sampler with its zones
        let text = std::fs::read_to_string(&c.instruments[0]).unwrap();
        let zones = crate::sampler::parse_sfz(&text, c.instruments[0].parent().unwrap()).unwrap();
        assert_eq!(zones.len(), 2);
        assert_eq!(zones[0].hikey, 59);
        // nothing converted twice
        assert!(convert_pending(&inst, &root).is_empty());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn gig_bank_converts_to_gigasampler_samples_folder() {
        let root = tmp("gig");
        let inst = root.join("Sampler Instruments");
        std::fs::create_dir_all(&inst).unwrap();
        let src = inst.join("Big.gig");
        std::fs::write(&src, dls_file(true)).unwrap();
        let c = convert_file(&src, &inst, &root).unwrap();
        assert_eq!(c.bank_dir.as_deref(), Some(inst.join("Big.bk").as_path()));
        assert!(root.join("Gigasampler Samples/Big.gig.Samples").is_dir());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn soundfont_bank_converts_when_a_file_is_around() {
        let Some(sf) = ["/home/me/Downloads/EarthBound.sf2", "/etc/alternatives/default-GM.sf2"].iter().map(PathBuf::from).find(|p| p.is_file()) else { return };
        if std::fs::metadata(&sf).map(|m| m.len()).unwrap_or(u64::MAX) > 60_000_000 {
            return;
        }
        let root = tmp("sf2");
        let inst = root.join("Sampler Instruments");
        std::fs::create_dir_all(&inst).unwrap();
        let src = inst.join("Test Bank.sf2");
        std::fs::copy(&sf, &src).unwrap();
        let c = convert_file(&src, &inst, &root).unwrap();
        assert!(c.instruments.len() > 1);
        assert!(c.bank_dir.unwrap().ends_with("Test Bank.bk"));
        assert!(root.join("SoundFont Samples/Test Bank.sf2.Samples").is_dir());
        let text = std::fs::read_to_string(&c.instruments[0]).unwrap();
        let zones = crate::sampler::parse_sfz(&text, c.instruments[0].parent().unwrap()).unwrap();
        assert!(!zones.is_empty());
        let _ = std::fs::remove_dir_all(&root);
    }
}
