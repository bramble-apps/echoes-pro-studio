//! The mixer as a project saves it (format-analysis §15, §23, §24 and the E07 send decode):
//! channel strips, their routing (sends, inputs, outputs), groups.
//!
//! - AuCO = one channel object per strip; Logic pre-allocates hundreds. Offsets from the chunk's
//!   start (36-byte header included): @0x28 type (0x40 Audio, 0x41 Input, 0x42 Aux, 0x43
//!   Instrument, 0x44 Output, 0x45 Bus, 0x46 Master), @0x2A its number (0 = "Aux 1"), @0x60 the
//!   name ("Aux 1"), @0x79 volume on the 0..127 fader scale (90 = 0 dB), @0x7A in use, @0x7D pan
//!   0..127 (64 = centre), @0x7E bit 0 mute, @0x7C bit 0 solo; the header's u32 @12 >> 16 is the
//!   channel number the strip's AuCU plug-ins name.
//! - Each strip has a 16-byte UUID after an 0xFF marker; a strip routed to a bus names that bus's
//!   UUID after it: a track's (or an aux's first) reference is its output bus, an aux's last
//!   one its input bus (E07, E10, E22, E23).
//! - A send is a 112-byte AuCU on the sending channel (slot 0 the first send, 1 the next): payload @0x2C the send's own
//!   UUID, @0x3C the destination bus's UUID. Its level (N11, -12 dB) is a fader position as a
//!   strip's: the whole step @0x11 and the u32 @0x18 (8.24 fixed point), both 0 for a new send
//!   at 0 dB. Post fader: @0x10 = 1; Pre fader (N12): @0x10 = 0 and @0x12 = 1.
//! - Group membership is the track's Envi payload byte 0x18 (group number, 0 = none); a group's
//!   settings are an unnamed global MSeq (id 0) whose payload bytes 0x46..0x49 are the link mask.

use std::collections::BTreeMap;

use crate::chunks::{self, Chunk};
use crate::plugin::Plugin;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StripKind {
    Audio,
    Input,
    Aux,
    Instrument,
    Output,
    Bus,
    Master,
    Other(u8),
}

impl StripKind {
    fn from_code(c: u8) -> StripKind {
        match c {
            0x40 => StripKind::Audio,
            0x41 => StripKind::Input,
            0x42 => StripKind::Aux,
            0x43 => StripKind::Instrument,
            0x44 => StripKind::Output,
            0x45 => StripKind::Bus,
            0x46 => StripKind::Master,
            c => StripKind::Other(c),
        }
    }
}

/// One channel strip (AuCO) in use.
#[derive(Clone, Debug, PartialEq)]
pub struct Strip {
    pub kind: StripKind,
    /// Its number in its kind from 0 ("Aux 1" = 0).
    pub number: u16,
    /// The channel number its plug-ins (AuCU) give.
    pub channel: u32,
    pub name: String,
    pub volume_db: f32,
    /// -1 (left) .. 1 (right).
    pub pan: f32,
    pub mute: bool,
    pub solo: bool,
    /// Buses (from 0 = "Bus 1"): an aux's input; where the strip's output goes (None: the
    /// Stereo Out).
    pub input_bus: Option<usize>,
    pub output_bus: Option<usize>,
    /// The strip's plug-ins in slot order (instrument slot 2, Audio FX from 3).
    pub plugins: Vec<Plugin>,
}

/// A send: from a strip (index in `Mixer::strips`) to a bus.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Send {
    pub from: usize,
    pub bus: usize,
    pub level_db: f32,
    pub pre: bool,
}

/// A mixer group: its number (1-based), name and Logic's link mask (MSeq bytes 0x46..0x49).
#[derive(Clone, Debug, PartialEq)]
pub struct Group {
    pub number: u8,
    pub name: String,
    pub mask: [u8; 4],
}

/// A new group's mask: Volume and Mute linked, Automation Mode on (format-analysis §25).
pub const DEFAULT_GROUP_MASK: [u8; 4] = [0x05, 0x00, 0x40, 0x81];

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Mixer {
    /// The strips in use (tracks', auxes', buses', outputs'), in file order.
    pub strips: Vec<Strip>,
    pub sends: Vec<Send>,
    pub groups: Vec<Group>,
    /// Per track (index in Project::tracks): its strip, and its group number (0 none).
    pub track_strip: Vec<Option<usize>>,
    pub track_group: Vec<u8>,
    /// The Stereo Out's Audio FX (the main output strip's plug-ins, in slot order), whether or
    /// not the strip itself is shown: GarageBand for iOS keeps its master chain (Track EQ,
    /// Multipressor, Limiter) on an "Output 1-2" object it doesn't mark in use.
    pub output: Vec<Plugin>,
}

impl Mixer {
    /// The aux strips (indexes in `strips`), in their number order.
    pub fn auxes(&self) -> Vec<usize> {
        let mut v: Vec<usize> = (0..self.strips.len()).filter(|&i| self.strips[i].kind == StripKind::Aux).collect();
        v.sort_by_key(|&i| self.strips[i].number);
        v
    }

    /// The sends of strip `s`.
    pub fn sends_of(&self, s: usize) -> Vec<Send> {
        self.sends.iter().filter(|x| x.from == s).copied().collect()
    }
}

/// Logic's 0..127 fader value to dB (90 = 0 dB, 127 = +6 dB, 63 ≈ −6 dB). Below 0 dB the law is
/// dB = 40·log10(v / 90) all the way down (13 send readouts from Logic, N11/N11b/N11c and the
/// knob down to −95 dB at 0.38, fit it to 0.01 dB); 0 is −∞ (−144 here).
pub fn fader_to_db(v: f32) -> f32 {
    if v <= 0.0 {
        -144.0
    } else if v >= 90.0 {
        (v - 90.0) * 6.0 / 37.0
    } else {
        (40.0 * (v as f64 / 90.0).log10()).max(-144.0) as f32
    }
}

/// A strip's fader position (0..127): the high-resolution value @0x98 (u32, 8.24 fixed point:
/// its top byte is the whole step, the byte @0x79 Logic also writes) when it agrees with @0x79,
/// else @0x79 (E23: 41 + 0x234FD7 / 2^24 = -13.6 dB, 63 + 0xC78F3C / 2^24 = -6.0 dB; an
/// untouched strip has 00 00 00 5A, i.e. 90.0 = 0 dB).
pub fn fader_at(r: &[u8]) -> f32 {
    let step = r[0x79];
    match r.get(0x98..0x9C) {
        Some(v) if v[3] == step => u32::from_le_bytes([v[0], v[1], v[2], v[3]]) as f32 / 16_777_216.0,
        _ => step as f32,
    }
}

/// The two fields of a fader position: the byte @0x79 (the whole step, as Logic writes it:
/// rounded down) and the u32 @0x98 (8.24 fixed point).
pub fn fader_fields(pos: f32) -> (u8, u32) {
    let pos = pos.clamp(0.0, 127.0);
    let hi = (pos as f64 * 16_777_216.0).round() as u32;
    ((hi >> 24) as u8, hi)
}

pub fn db_to_fader(db: f32) -> f32 {
    if db <= -144.0 {
        0.0
    } else if db >= 0.0 {
        (90.0 + db * 37.0 / 6.0).min(127.0)
    } else {
        (90.0 * 10f64.powf(db as f64 / 40.0)).clamp(0.0, 90.0) as f32
    }
}

/// A send unit's level (dB) and Pre fader (the payload; see the module notes).
pub fn send_fields(pl: &[u8]) -> (f32, bool) {
    let step = pl[0x11];
    let hi = u32::from_le_bytes(pl[0x18..0x1C].try_into().unwrap());
    let db = if step == 0 && hi == 0 { 0.0 } else if (hi >> 24) as u8 == step { fader_to_db(hi as f32 / 16_777_216.0) } else { fader_to_db(step as f32) };
    (db, pl[0x10] == 0 && pl[0x12] == 1)
}

/// Writes a send's level and Pre fader into its unit's payload (`send_fields` reads them).
pub fn set_send_fields(pl: &mut [u8], level_db: f32, pre: bool) {
    if level_db.abs() < 0.05 {
        pl[0x11] = 0;
        pl[0x18..0x1C].fill(0);
    } else {
        let (step, hi) = fader_fields(db_to_fader(level_db));
        pl[0x11] = step;
        pl[0x18..0x1C].copy_from_slice(&hi.to_le_bytes());
    }
    pl[0x10] = u8::from(!pre);
    pl[0x12] = u8::from(pre);
}

pub(crate) fn uuid_after_marker(r: &[u8]) -> Option<(usize, [u8; 16])> {
    // the strip's own UUID: the first 0xFF marker followed by 16 non-zero bytes past the name
    (0xA0..r.len().saturating_sub(16)).find_map(|o| {
        let u: [u8; 16] = r.get(o + 1..o + 17)?.try_into().ok()?;
        (r[o] == 0xFF && u.iter().filter(|b| **b != 0).count() >= 8 && u[0] != 0xEE).then_some((o + 1, u))
    })
}

/// The strip each track's channel object names: a track's Envi holds its channel strip's UUID
/// (the AuCO's own, after its 0xFF marker). By channel object.
pub fn track_strip_uuids(live: &[&Chunk]) -> std::collections::HashMap<u32, [u8; 16]> {
    let mut out = std::collections::HashMap::new();
    let strips: Vec<[u8; 16]> = live.iter().filter(|c| c.is("AuCO") && c.layout_known() && c.raw.len() > 0xC0).filter_map(|c| uuid_after_marker(c.raw).map(|x| x.1)).collect();
    for r in crate::project::track_rows(live) {
        let Some(e) = live.iter().rev().find(|c| c.is("Envi") && c.layout_known() && c.id >> 16 == r.channel) else { continue };
        if let Some(u) = strips.iter().find(|u| e.raw.windows(16).any(|w| w == &u[..])) {
            out.insert(r.channel, *u);
        }
    }
    out
}

/// A strip Studio shows: in use (byte 0x7A set) or named by a track, not the Master.
pub fn strip_shown(raw: &[u8], named: &std::collections::HashSet<[u8; 16]>) -> bool {
    raw.len() > 0xC0 && StripKind::from_code(raw[0x28]) != StripKind::Master && (raw[0x7A] != 0 || uuid_after_marker(raw).is_some_and(|(_, u)| named.contains(&u)))
}

/// GarageBand for iOS's master Echo and Reverb: plug-ins on channels that have no channel
/// object (Logic shows them as the "Echo" and "Reverb" auxes on Bus 1 and Bus 2), fed by each
/// track's two 80-byte send units (slot 0 the first effect, slot 1 the second; the level a
/// fader position, u32 @0x18 in 8.24 fixed point as a send's; 0 = off). Added as aux strips with
/// their sends.
fn gb_master_effects(live: &[&Chunk], out_ch: Option<u32>, m: &mut Mixer) {
    let slots = crate::plugin::studio_slots(live.iter().copied());
    let slot_of = |c: &Chunk| slots.get(&c.start).copied().unwrap_or(c.u32_at(16).unwrap_or(0) >> 16);
    let ch_of = |c: &Chunk| c.u32_at(12).unwrap_or(0) >> 16;
    // (every full channel object, whatever its version; GarageBand's effect channels have
    // only a short stub)
    let with_object: std::collections::HashSet<u32> = live.iter().filter(|c| c.is("AuCO") && c.raw.len() > 0xC0).map(|c| ch_of(c)).collect();
    let mut fx: BTreeMap<u32, Plugin> = BTreeMap::new();
    for c in live.iter().filter(|c| c.is("AuCU") && c.raw.len() != 112) {
        let ch = ch_of(c);
        if with_object.contains(&ch) || Some(ch) == out_ch || fx.contains_key(&ch) {
            continue;
        }
        if let Some(mut u) = crate::plugin::read_unit(c.payload).filter(|u| !u.name.is_empty()) {
            u.channel = ch;
            // (an aux's effects start at slot 3)
            u.slot = slot_of(c).max(3);
            u.bypass = crate::plugin::bypassed(c.payload);
            fx.insert(ch, u);
        }
    }
    if fx.is_empty() {
        return;
    }
    let used: std::collections::HashSet<usize> = m.strips.iter().flat_map(|s| [s.input_bus, s.output_bus]).flatten().chain(m.sends.iter().map(|x| x.bus)).collect();
    let mut bus = 0usize;
    let mut number = m.strips.iter().filter(|s| s.kind == StripKind::Aux).map(|s| s.number + 1).max().unwrap_or(0);
    let mut buses = Vec::new();
    for (ch, u) in fx {
        while used.contains(&bus) {
            bus += 1;
        }
        m.strips.push(Strip { kind: StripKind::Aux, number, channel: ch, name: u.name.clone(), volume_db: 0.0, pan: 0.0, mute: false, solo: false, input_bus: Some(bus), output_bus: None, plugins: vec![u] });
        buses.push(bus);
        bus += 1;
        number += 1;
    }
    for c in live.iter().filter(|c| c.is("AuCU") && c.raw.len() == 80 && c.payload.len() >= 0x1C) {
        let (ch, slot) = (ch_of(c), (c.u32_at(16).unwrap_or(0) >> 16) as usize);
        let Some(&to) = buses.get(slot) else { continue };
        let Some(from) = m.strips.iter().position(|s| s.channel == ch && matches!(s.kind, StripKind::Audio | StripKind::Instrument)) else { continue };
        let hi = u32::from_le_bytes(c.payload[0x18..0x1C].try_into().unwrap());
        if hi == 0 {
            continue;
        }
        m.sends.push(Send { from, bus: to, level_db: fader_to_db(hi as f32 / 16_777_216.0), pre: false });
    }
}

/// Reads the mixer from a project's chunks into `p.mixer`; sets the tracks' volume, pan, mute
/// and solo from their strips.
pub fn read(live: &[&Chunk], p: &mut crate::Project) {
    // (slots as Logic 12 numbers them: plugin.rs studio_slots)
    let slots = crate::plugin::studio_slots(live.iter().copied());
    let slot_of = |c: &Chunk| slots.get(&c.start).copied().unwrap_or(c.u32_at(16).unwrap_or(0) >> 16);
    let mut m = Mixer::default();
    // the strips in use, and every strip's UUID (a bus is named by its UUID even when unused)
    let objects: Vec<&&Chunk> = live.iter().filter(|c| c.is("AuCO") && c.layout_known() && c.raw.len() > 0xC0).collect();
    let mut uuids: Vec<([u8; 16], StripKind, u16)> = Vec::new();
    for c in &objects {
        if let Some((_, u)) = uuid_after_marker(c.raw) {
            uuids.push((u, StripKind::from_code(c.raw[0x28]), u16::from_le_bytes([c.raw[0x2A], c.raw[0x2B]])));
        }
    }
    let known: std::collections::HashSet<[u8; 16]> = uuids.iter().map(|x| x.0).collect();
    let by_track = track_strip_uuids(live);
    let named: std::collections::HashSet<[u8; 16]> = by_track.values().copied().collect();
    let mut strip_uuid: Vec<Option<[u8; 16]>> = Vec::new();
    let mut refs: Vec<Vec<[u8; 16]>> = Vec::new();
    for c in &objects {
        let r = c.raw;
        let kind = StripKind::from_code(r[0x28]);
        let number = u16::from_le_bytes([r[0x2A], r[0x2B]]);
        if !strip_shown(r, &named) {
            continue;
        }
        strip_uuid.push(uuid_after_marker(r).map(|x| x.1));
        let name = r[0x61..0x70].split(|b| *b == 0).next().map(|n| String::from_utf8_lossy(n).into_owned()).unwrap_or_default();
        // the other strips' UUIDs named after the strip's own one
        let mut rs = Vec::new();
        if let Some((at, _)) = uuid_after_marker(r) {
            let mut o = at + 16;
            while o + 16 <= r.len() {
                let u: [u8; 16] = r[o..o + 16].try_into().unwrap();
                if known.contains(&u) {
                    rs.push(u);
                    o += 16;
                } else {
                    o += 1;
                }
            }
        }
        refs.push(rs);
        m.strips.push(Strip { kind, number, channel: c.u32_at(12).unwrap_or(0) >> 16, name, volume_db: fader_to_db(fader_at(r)), pan: ((r[0x7D] as f32 - 64.0) / 63.0).clamp(-1.0, 1.0), mute: r[0x7E] & 1 != 0, solo: r[0x7C] & 1 != 0, input_bus: None, output_bus: None, plugins: Vec::new() });
    }
    let bus_of = |u: &[u8; 16]| uuids.iter().find(|x| &x.0 == u && x.1 == StripKind::Bus).map(|x| x.2 as usize);
    for (s, rs) in m.strips.iter_mut().zip(&refs) {
        let buses: Vec<usize> = rs.iter().filter_map(bus_of).collect();
        if s.kind == StripKind::Aux {
            s.input_bus = buses.last().copied();
            if buses.len() > 1 {
                s.output_bus = buses.first().copied();
            }
        } else {
            s.output_bus = buses.first().copied();
        }
    }
    // plug-ins by channel; sends (slot 0)
    for c in live.iter().filter(|c| c.is("AuCU")) {
        let ch = c.u32_at(12).unwrap_or(0) >> 16;
        let slot = slot_of(c);
        let Some(si) = m.strips.iter().position(|s| s.channel == ch && s.kind != StripKind::Bus) else { continue };
        // (a send unit: 112 bytes naming a bus; slots 0, 1 … are the sends in order)
        if c.raw.len() == 112 && c.payload.len() >= 0x4C {
            let pl = c.payload;
            let dest: [u8; 16] = pl[0x3C..0x4C].try_into().unwrap();
            if let Some(bus) = bus_of(&dest) {
                let (level_db, pre) = send_fields(pl);
                m.sends.push(Send { from: si, bus, level_db, pre });
            }
            continue;
        }
        if let Some(mut u) = crate::plugin::read_unit(c.payload) {
            u.channel = ch;
            u.slot = slot;
            u.bypass = crate::plugin::bypassed(c.payload);
            m.strips[si].plugins.push(u);
        }
    }
    for s in &mut m.strips {
        s.plugins.sort_by_key(|u| u.slot);
    }
    // the Stereo Out's chain: the plug-ins on the main output's channel (Logic's Output
    // object 0; GarageBand for iOS's "Output 1-2", type 0x4C)
    let out_ch = objects.iter().find(|c| {
        let r = c.raw;
        let name = r[0x61..0x70].split(|b| *b == 0).next().unwrap_or_default();
        let number = u16::from_le_bytes([r[0x2A], r[0x2B]]);
        (matches!(r[0x28], 0x44 | 0x4C) && number == 0) || name == b"Output 1-2" || name == b"Stereo Out"
    });
    if let Some(oc) = out_ch {
        let ch = oc.u32_at(12).unwrap_or(0) >> 16;
        for c in live.iter().filter(|c| c.is("AuCU") && c.raw.len() != 112 && c.u32_at(12).unwrap_or(0) >> 16 == ch) {
            if let Some(mut u) = crate::plugin::read_unit(c.payload).filter(|u| !u.name.is_empty()) {
                u.channel = ch;
                u.slot = slot_of(c);
                u.bypass = crate::plugin::bypassed(c.payload);
                m.output.push(u);
            }
        }
        m.output.sort_by_key(|u| u.slot);
    }
    gb_master_effects(live, out_ch.map(|c| c.u32_at(12).unwrap_or(0) >> 16), &mut m);
    // aux names: the aux tracks' environment objects (type 0x1224) in order, when they match
    let aux_envi: Vec<String> = live.iter().filter(|c| c.is("Envi") && c.layout_known() && c.payload.get(0x94..0x96) == Some(&[0x24, 0x12])).filter_map(|c| chunks::short_string(c.payload, 158)).collect();
    let auxes = m.auxes();
    if aux_envi.len() == auxes.len() {
        for (k, a) in auxes.into_iter().enumerate() {
            if !aux_envi[k].is_empty() {
                m.strips[a].name = aux_envi[k].clone();
            }
        }
    }
    // the tracks' strips: the instrument tracks (channel-object order) take the instrument
    // strips in channel order (as project.rs gives them their plug-ins), the audio tracks the
    // audio strips
    // (first by the strip each track's channel object names; the rest in order)
    let mut track_strip = vec![None; p.tracks.len()];
    for (i, t) in p.tracks.iter().enumerate() {
        if let Some(u) = by_track.get(&t.channel) {
            track_strip[i] = strip_uuid.iter().position(|x| x.as_ref() == Some(u));
        }
    }
    // (an older channel object names its strip itself: plugin.rs old_strip_links)
    let links = crate::plugin::old_strip_links(live);
    for (i, t) in p.tracks.iter().enumerate() {
        if track_strip[i].is_some() {
            continue;
        }
        if let Some(&(ch, kind)) = links.get(&t.channel) {
            let want = if kind == 0x40 { StripKind::Audio } else { StripKind::Instrument };
            track_strip[i] = m.strips.iter().position(|s| s.channel == ch && s.kind == want);
        }
    }
    let taken: std::collections::HashSet<usize> = track_strip.iter().flatten().copied().collect();
    for (want_audio, kind) in [(false, StripKind::Instrument), (true, StripKind::Audio)] {
        // (a row on an aux or output channel takes no track strip)
        let mut order: Vec<usize> = (0..p.tracks.len()).filter(|&i| track_strip[i].is_none() && (p.tracks[i].kind == crate::TrackKind::Audio) == want_audio && !crate::project::bus_track(&p.tracks[i])).collect();
        order.sort_by_key(|&i| p.tracks[i].channel);
        let mut chans: Vec<u32> = Vec::new();
        for &i in &order {
            if !chans.contains(&p.tracks[i].channel) {
                chans.push(p.tracks[i].channel);
            }
        }
        let mut strips: Vec<usize> = (0..m.strips.len()).filter(|&s| m.strips[s].kind == kind && !taken.contains(&s)).collect();
        if kind == StripKind::Instrument {
            strips.retain(|&s| m.strips[s].plugins.iter().any(|u| u.name != "Klopfgeist"));
        }
        strips.sort_by_key(|&s| m.strips[s].channel);
        for (k, ch) in chans.iter().enumerate() {
            let Some(&s) = strips.get(k) else { break };
            for i in order.iter().copied().filter(|&i| p.tracks[i].channel == *ch) {
                track_strip[i] = Some(s);
            }
        }
    }
    for (i, s) in track_strip.iter().enumerate() {
        if let Some(s) = s {
            let st = &m.strips[*s];
            let t = &mut p.tracks[i];
            t.volume_db = st.volume_db;
            t.pan = st.pan;
            t.mute = st.mute;
            t.solo = st.solo;
        }
    }
    m.track_strip = track_strip;
    // groups: membership from each track's Envi, settings from the group sequences
    let mut member: BTreeMap<u32, u8> = BTreeMap::new();
    for c in live.iter().filter(|c| c.is("Envi") && c.layout_known()) {
        if let Some(&g) = c.payload.get(0x18) {
            member.insert(c.id >> 16, g);
        }
    }
    m.track_group = p.tracks.iter().map(|t| member.get(&t.channel).copied().filter(|g| *g < 33).unwrap_or(0)).collect();
    let settings: Vec<(String, [u8; 4])> = live
        .iter()
        .filter(|c| c.is("MSeq") && c.id == 0 && c.layout_known())
        .filter_map(|c| {
            let mask: [u8; 4] = c.payload.get(0x46..0x4A)?.try_into().ok()?;
            let name = chunks::short_string(c.payload, 16).unwrap_or_default();
            (mask[3] & 0x80 != 0 && name != "Untitled" && name != "TRASH").then_some((name, mask))
        })
        .collect();
    let top = m.track_group.iter().copied().max().unwrap_or(0);
    for g in 1..=top {
        let (name, mask) = settings.get(g as usize - 1).cloned().unwrap_or((String::new(), DEFAULT_GROUP_MASK));
        m.groups.push(Group { number: g, name, mask });
    }
    p.mixer = m;
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_fader_is_read_and_written_in_high_resolution() {
        // E23's two measured strips
        let mut r = vec![0u8; 0xA0];
        r[0x79] = 63;
        r[0x98..0x9C].copy_from_slice(&[0x3C, 0x8F, 0xC7, 0x3F]);
        assert!((fader_to_db(fader_at(&r)) - -6.0).abs() < 0.05, "{}", fader_to_db(fader_at(&r)));
        r[0x79] = 41;
        r[0x98..0x9C].copy_from_slice(&[0xD7, 0x4F, 0x23, 0x29]);
        assert!((fader_to_db(fader_at(&r)) - -13.6).abs() < 0.05);
        // untouched: 90.0
        r[0x79] = 90;
        r[0x98..0x9C].copy_from_slice(&[0, 0, 0, 0x5A]);
        assert_eq!(fader_at(&r), 90.0);
        assert_eq!(fader_fields(90.0), (90, 0x5A00_0000));
        assert_eq!(fader_fields(db_to_fader(-13.6)).0, 41, "the whole step rounded down, as Logic");
    }

    use super::*;

    fn sample(name: &str) -> Option<crate::Project> {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../testdata-private/sample-files").join(name);
        dir.exists().then(|| crate::open(&dir).expect("opens"))
    }

    #[test]
    fn fader_scale() {
        assert_eq!(fader_to_db(90.0), 0.0);
        assert!((fader_to_db(63.0) + 6.2).abs() < 0.3);
        assert!((fader_to_db(127.0) - 6.0).abs() < 0.01);
        assert!((db_to_fader(fader_to_db(41.0)) - 41.0).abs() < 0.01);
    }

    /// Logic's send knob: accessibility value (8.24 fixed point position) -> readout (DIFFS.txt).
    #[test]
    fn fader_law_matches_logic() {
        let pairs = [(1509949440u32, 0.0f32), (1501283000, -0.1), (1450315000, -0.7), (797007700, -11.1), (752423800, -12.1), (200199400, -35.1), (28442350, -69.0), (10091860, -87.0), (8994397, -89.0), (8016286, -91.0), (7144544, -93.0), (6367603, -95.0)];
        for (raw, db) in pairs {
            let got = fader_to_db(raw as f32 / 16_777_216.0);
            assert!((got - db).abs() < 0.05, "{raw}: {got} vs {db}");
            let back = fader_to_db(fader_fields(db_to_fader(db)).1 as f32 / 16_777_216.0);
            assert!((back - db).abs() < 0.05, "{db}: round trip {back}");
        }
        // Echoes W16 (Studio's -12.0 dB, same law): Logic's knob reads -12.1, its nearest knob step
        // there (the knob steps about 1 dB near -12: -11.1, -12.1), not a different law
        let w16 = fader_to_db(756767400.0 / 16_777_216.0);
        assert!((w16 + 12.0).abs() < 0.01 && (w16 + 12.1).abs() <= 0.1001);
        assert_eq!(fader_to_db(0.0), -144.0);
        assert_eq!(db_to_fader(-144.0), 0.0);
    }

    #[test]
    fn reads_a_send_and_its_aux() {
        let Some(p) = sample("E07-send-bus1.logicx") else { return };
        let m = &p.mixer;
        let auxes = m.auxes();
        assert_eq!(auxes.len(), 1);
        let aux = &m.strips[auxes[0]];
        assert_eq!(aux.input_bus, Some(0), "Aux 1 takes Bus 1");
        assert_eq!(m.sends.len(), 1);
        let s = m.sends[0];
        assert_eq!(s.bus, 0);
        assert_eq!(m.strips[s.from].kind, StripKind::Instrument);
        // the sending strip is the instrument track's
        let t = m.track_strip.iter().position(|x| *x == Some(s.from));
        assert!(t.is_some());
        assert_eq!(s.level_db, 0.0);
    }

    #[test]
    fn reads_a_summing_stack_output() {
        let Some(p) = sample("E10-summing-stack.logicx") else { return };
        let m = &p.mixer;
        let names: Vec<&str> = m.auxes().iter().map(|&a| m.strips[a].name.as_str()).collect();
        assert_eq!(names, ["Aux 1", "Sum 2"]);
        let inst: Vec<&Strip> = m.strips.iter().filter(|s| s.kind == StripKind::Instrument).collect();
        assert!(inst.len() >= 2);
        assert!(inst.iter().all(|s| s.output_bus == Some(1)), "both stack members go to Bus 2");
    }

    #[test]
    fn reads_drum_machine_sends_and_aux_chain() {
        let Some(p) = sample("E22-drum-machine-designer.logicx") else { return };
        let m = &p.mixer;
        // the pads send to the kit's reverb (Bus 4), some also to its delay (Bus 5)
        let to = |b| m.sends.iter().filter(|s| s.bus == b).count();
        assert!(to(3) >= 20, "{:?}", m.sends);
        assert!(to(4) >= 1, "{:?}", m.sends);
        assert_eq!(to(3) + to(4), m.sends.len());
        // Aux 4 takes Bus 4 and returns into the kit's sum on Bus 3
        let a4 = m.strips.iter().find(|s| s.kind == StripKind::Aux && s.number == 3).unwrap();
        assert_eq!((a4.input_bus, a4.output_bus), (Some(3), Some(2)));
    }

    #[test]
    fn reads_volume_mute_and_groups() {
        // (E23 opens on its alternative 001 now; the fader and mute were set in 000)
        let e23 = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../testdata-private/sample-files/E23-live-loops-base.logicx");
        let alt = e23.join("Alternatives/000");
        if let Some(p) = std::fs::read(alt.join("ProjectData")).ok().map(|d| crate::project::open_alternative(&e23, &alt, &d).expect("opens")) {
            let s = p.mixer.strips.iter().find(|s| s.kind == StripKind::Instrument && s.number == 0).unwrap();
            assert!(s.mute);
            // (the high-resolution fader @0x98: 41.14, -13.6 dB as set; the byte @0x79 alone says 41)
            assert!((s.volume_db - -13.6).abs() < 0.05, "{}", s.volume_db);
        }
        if let Some(p) = sample("E24-groups.logicx") {
            let m = &p.mixer;
            let g: Vec<u8> = m.track_group.clone();
            assert!(g.contains(&1) && g.contains(&2), "{g:?}");
            assert_eq!(m.groups.len(), 2);
            assert_eq!(m.groups[0].mask, [0x0f, 0x81, 0xb7, 0x84]);
            assert_eq!(m.groups[1].mask, DEFAULT_GROUP_MASK);
        }
    }
}
