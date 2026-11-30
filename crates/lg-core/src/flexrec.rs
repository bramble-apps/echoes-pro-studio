//! Flex Time and Flex Pitch as Logic saves them (sample files N60a/N60/N60b and N61a/N61, all
//! E24 with a saved Flex step as ProjectData).
//!
//! The track's Flex mode is a 22-byte block near the end of its Envi chunk (61 bytes from the
//! end: the track name sits before it). An audio region with Flex on gets a container in its
//! own EvSq, in front of the region record: a 5-unit head (kind 0x24 at the region origin
//! 0x8700, units 0xbc / 0x8a / 0x89), then one 80-byte record per Flex marker (unit 0 byte 7 =
//! 0xaa; the first marker byte 6 = 07, the end marker byte 6 = 03): u32 @0 = the marker's place
//! in the audio file (samples), @10..16 = where it plays (48.16 fixed ticks from the region
//! start; unflexed = samples x ticks per sample), byte 5 flags (0x40 a marker Logic made from a
//! transient, 0x20 one placed by hand), @16 u32 and the f32 @40 = Logic's transient analysis
//! (kept as read). The end marker's place is the region's length in samples. Moving a marker
//! rewrites its @10..16 and sets head unit 3 bit 0x40 (time edited; head byte 13 is Logic's edit
//! count, not kept); a
//! Flex Pitch note edit sets head unit 3 byte 5 = 06. Flex Pitch notes are the same records (one
//! per detected note, N61c: four tones): f32 @40 the detected pitch (MIDI note number), f32 @32
//! the note's pitch offset in semitones (0.0, +1.0, +2.0 in N61c/N61d), byte 6 bit 0x80 once a
//! note's pitch was edited.

use crate::chunks;

const REC: usize = 80;
/// The Flex block: 22 bytes starting this many bytes before the end of the track's Envi payload.
const BLOCK_FROM_END: usize = 61;
pub const BLOCK_LEN: usize = 22;

/// The track's Flex mode blocks as Logic writes them.
pub const MODE_OFF: [u8; BLOCK_LEN] = [0; BLOCK_LEN];
/// Flex on, Automatic (Polyphonic), nothing edited yet (N60a).
pub const MODE_AUTO: [u8; BLOCK_LEN] = [6, 1, 6, 0, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 0];
/// Flex Time Polyphonic after the first marker edit (Logic resolves Automatic; N60).
pub const MODE_POLY: [u8; BLOCK_LEN] = [5, 0, 5, 0, 0, 0, 0, 0, 0x30, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0x0a];
/// Flex Pitch (N61a).
pub const MODE_PITCH: [u8; BLOCK_LEN] = [0x0a, 3, 0x0a, 0, 0, 0, 0, 0, 0x30, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0x0a];

/// The command names this module's writers back (Flex in the track header / editor).
pub const COMMANDS: &[&str] = &[];

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Flex {
    pub seqs: Vec<Seq>,
    pub tracks: Vec<Track>,
}

/// A track's Flex block (its Envi chunk's id).
#[derive(Clone, Debug, PartialEq)]
pub struct Track {
    pub envi: u32,
    pub block: [u8; BLOCK_LEN],
    read: [u8; BLOCK_LEN],
}

/// One 80-byte Flex marker record.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Marker {
    pub raw: [u8; REC],
}

impl Marker {
    fn blank(kind: u8, flags: u8) -> Marker {
        let mut raw = [0u8; REC];
        raw[5] = flags;
        raw[6] = kind;
        raw[7] = 0xaa;
        for u in 1..5 {
            raw[u * 16 + 7] = 0x88;
        }
        Marker { raw }
    }

    /// The marker's place in the audio file, in samples.
    pub fn src(&self) -> u32 {
        u32::from_le_bytes(self.raw[0..4].try_into().unwrap())
    }

    /// Where it plays: ticks from the region start, 16.16-style fixed point (x 65536).
    pub fn pos(&self) -> u64 {
        let mut b = [0u8; 8];
        b[..6].copy_from_slice(&self.raw[10..16]);
        u64::from_le_bytes(b)
    }

    pub fn set_pos(&mut self, v: u64) {
        self.raw[10..16].copy_from_slice(&v.to_le_bytes()[..6]);
    }

    pub fn flags(&self) -> u8 {
        self.raw[5]
    }

    /// Flex Pitch: the note's detected pitch (MIDI note number, f32 @40; 50.0 = D3).
    pub fn detected_pitch(&self) -> f32 {
        f32::from_le_bytes(self.raw[40..44].try_into().unwrap())
    }

    /// Flex Pitch: the note's pitch offset in semitones (f32 @32, N61c/N61d).
    pub fn pitch_offset(&self) -> f32 {
        f32::from_le_bytes(self.raw[32..36].try_into().unwrap())
    }

    /// Set the Flex Pitch offset (Logic marks the note edited: byte 6 bit 0x80).
    pub fn set_pitch_offset(&mut self, semitones: f32) {
        self.raw[32..36].copy_from_slice(&semitones.to_le_bytes());
        self.raw[6] |= 0x80;
    }
}

/// An audio region's sequence (EvSq) with or without a Flex container.
#[derive(Clone, Debug, PartialEq)]
pub struct Seq {
    pub id: u32,
    /// Which EvSq with this id (from 1, in file order).
    pub occ: usize,
    read: Vec<u8>,
    /// The container head (None: Flex off for the region).
    pub head: Option<[u8; REC]>,
    pub markers: Vec<Marker>,
    /// The region record and what follows it.
    pub rest: Vec<u8>,
}

fn is_head(u: &[u8]) -> bool {
    u.len() >= REC && u[0] == 0x24 && u[7] == 0 && u[39] == 0xbc && u[55] == 0x8a
}

impl Seq {
    pub fn parse(id: u32, occ: usize, p: &[u8]) -> Seq {
        let mut s = Seq { id, occ, read: p.to_vec(), head: None, markers: Vec::new(), rest: p.to_vec() };
        if is_head(p) {
            let mut at = REC;
            let mut m = Vec::new();
            while at + REC <= p.len() && p[at + 7] == 0xaa {
                m.push(Marker { raw: p[at..at + REC].try_into().unwrap() });
                at += REC;
            }
            s.head = Some(p[..REC].try_into().unwrap());
            s.markers = m;
            s.rest = p[at..].to_vec();
        }
        s
    }

    /// The `occ`th EvSq with this id in a ProjectData file.
    pub fn read_at(data: &[u8], id: u32, occ: usize) -> Option<Seq> {
        let c = chunks::walk(data).ok()?.into_iter().filter(|c| c.is("EvSq") && c.id == id).nth(occ.checked_sub(1)?)?;
        Some(Seq::parse(id, occ, c.payload))
    }

    pub fn bytes(&self) -> Vec<u8> {
        let mut out = Vec::new();
        if let Some(h) = &self.head {
            out.extend_from_slice(h);
            for m in &self.markers {
                out.extend_from_slice(&m.raw);
            }
        }
        out.extend_from_slice(&self.rest);
        out
    }

    /// Flex on for the region: the container with its start and end markers, the region
    /// `samples` long, `per_sample` ticks per sample x 65536.
    pub fn turn_on(&mut self, samples: u32, per_sample: f64) {
        if self.head.is_some() {
            return;
        }
        let mut h = [0u8; REC];
        h[..16].copy_from_slice(&[0x24, 0, 0, 0, 0, 0x87, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0x20]);
        h[16..32].copy_from_slice(&[0x60, 0, 0, 0, 3, 0, 0, 0x89, 0, 0, 0, 0, 0xff, 0xff, 0xff, 0x3f]);
        h[32..48].copy_from_slice(&[0x28, 0, 0, 0, 0, 0, 0, 0xbc, 0, 0, 0, 0, 4, 0, 0, 0]);
        h[48..64].copy_from_slice(&[0x80, 6, 0, 0, 0, 0, 6, 0x8a, 1, 0, 0, 0, 0, 0, 0, 0]);
        h[64 + 7] = 0x89;
        self.head = Some(h);
        let mut end = Marker::blank(3, 0);
        end.raw[0..4].copy_from_slice(&samples.to_le_bytes());
        end.set_pos((samples as f64 * per_sample).floor() as u64);
        self.markers = vec![Marker::blank(7, 0), end];
        if self.rest.len() > 8 {
            self.rest[8] = 0x24;
        }
    }

    /// Flex off: the container goes (the region record as before Flex).
    pub fn turn_off(&mut self) {
        if self.head.take().is_some() {
            self.markers.clear();
            if self.rest.len() > 8 {
                self.rest[8] = 0;
            }
        }
    }

    /// Head unit 3 bit 0x40: a marker was moved.
    pub fn mark_time_edited(&mut self) {
        if let Some(h) = &mut self.head {
            h[48] |= 0x40;
        }
    }

    /// Head unit 3 byte 5 = 06: a Flex Pitch note was edited.
    pub fn mark_pitch_edited(&mut self) {
        if let Some(h) = &mut self.head {
            h[53] = 6;
        }
    }

    /// Move marker `i` to `pos` (fixed ticks from the region start), as a drag in Flex Time.
    pub fn move_marker(&mut self, i: usize, pos: u64) {
        if let Some(m) = self.markers.get_mut(i) {
            m.set_pos(pos);
            self.mark_time_edited();
        }
    }
}

/// A track's Envi chunk found by its name.
pub fn envi_of(data: &[u8], name: &str) -> Option<u32> {
    let pat = name.as_bytes();
    chunks::walk(data).ok()?.into_iter().filter(|c| c.is("Envi") && c.payload.len() > BLOCK_FROM_END + 0x100).find(|c| c.payload[..0x100.min(c.payload.len())].windows(pat.len() + 1).any(|w| &w[..pat.len()] == pat && w[pat.len()] == 0)).map(|c| c.id)
}

impl Track {
    pub fn read_at(data: &[u8], envi: u32) -> Option<Track> {
        let c = chunks::walk(data).ok()?.into_iter().find(|c| c.is("Envi") && c.id == envi)?;
        let at = c.payload.len().checked_sub(BLOCK_FROM_END)?;
        let block: [u8; BLOCK_LEN] = c.payload[at..at + BLOCK_LEN].try_into().ok()?;
        Some(Track { envi, block, read: block })
    }
}

/// The Flex containers and the tracks' Flex blocks in a ProjectData file.
pub fn read(data: &[u8]) -> Flex {
    let mut f = Flex::default();
    let Ok(all) = chunks::walk(data) else { return f };
    let mut seen: std::collections::HashMap<u32, usize> = Default::default();
    for c in &all {
        if c.is("EvSq") {
            let n = seen.entry(c.id).or_default();
            *n += 1;
            // (a take folder's records look alike: a Flex container has its markers after the head)
            if is_head(c.payload) && c.payload.get(REC + 7) == Some(&0xaa) {
                f.seqs.push(Seq::parse(c.id, *n, c.payload));
            }
        } else if c.is("Envi") && c.payload.len() > BLOCK_FROM_END + 0x100 {
            let at = c.payload.len() - BLOCK_FROM_END;
            let block: [u8; BLOCK_LEN] = c.payload[at..at + BLOCK_LEN].try_into().unwrap();
            if block != MODE_OFF && block[0] != 0 && block[0] == block[2] {
                f.tracks.push(Track { envi: c.id, block, read: block });
            }
        }
    }
    f
}

/// `data` with the edited Flex sequences and blocks written (others left as they are).
pub fn write(f: &Flex, data: &[u8]) -> Vec<u8> {
    let Ok(all) = chunks::walk(data) else { return data.to_vec() };
    let mut new: std::collections::BTreeMap<usize, Vec<u8>> = Default::default();
    for s in &f.seqs {
        let b = s.bytes();
        if b == s.read {
            continue;
        }
        let ev: Vec<&chunks::Chunk> = all.iter().filter(|c| c.is("EvSq") && c.id == s.id).collect();
        let c = ev.iter().find(|c| c.payload == &s.read[..]).or_else(|| ev.get(s.occ.wrapping_sub(1)));
        if let Some(c) = c {
            new.insert(c.start, b);
        }
    }
    for t in &f.tracks {
        if t.block == t.read {
            continue;
        }
        if let Some(c) = all.iter().find(|c| c.is("Envi") && c.id == t.envi) {
            let mut p = c.payload.to_vec();
            let at = p.len() - BLOCK_FROM_END;
            p[at..at + BLOCK_LEN].copy_from_slice(&t.block);
            new.insert(c.start, p);
        }
    }
    if new.is_empty() {
        return data.to_vec();
    }
    let mut out = data[..24].to_vec();
    for c in &all {
        match new.get(&c.start) {
            Some(p) => {
                let mut h = c.raw[..36].to_vec();
                h[28..36].copy_from_slice(&(p.len() as u64).to_le_bytes());
                out.extend(h);
                out.extend_from_slice(p);
            }
            None => out.extend_from_slice(c.raw),
        }
    }
    let body = (out.len() - 24) as u32;
    out[0x10..0x14].copy_from_slice(&body.to_le_bytes());
    out
}

impl Flex {
    /// The sequence (read, or added from `data` when Flex is off for it).
    pub fn seq(&mut self, data: &[u8], id: u32, occ: usize) -> Option<&mut Seq> {
        if !self.seqs.iter().any(|s| s.id == id && s.occ == occ) {
            self.seqs.push(Seq::read_at(data, id, occ)?);
        }
        self.seqs.iter_mut().find(|s| s.id == id && s.occ == occ)
    }

    /// The track's block (read, or added from `data`).
    pub fn track(&mut self, data: &[u8], envi: u32) -> Option<&mut Track> {
        if !self.tracks.iter().any(|t| t.envi == envi) {
            self.tracks.push(Track::read_at(data, envi)?);
        }
        self.tracks.iter_mut().find(|t| t.envi == envi)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::r8::{check, edited, k, sample, Key};

    /// Logic's per-region edit count (region record byte 13) and the selection (byte 15 bit 7).
    /// Envi: only the Flex block compared (Logic rewrites the rest on every save).
    fn mask(key: &Key, pl: &mut Vec<u8>) {
        if key.0 == "Envi" && pl.len() > BLOCK_FROM_END {
            let at = pl.len() - BLOCK_FROM_END;
            let keep = pl[at..at + BLOCK_LEN].to_vec();
            pl.fill(0);
            pl[at..at + BLOCK_LEN].copy_from_slice(&keep);
        }
        if key.0 == "EvSq" {
            for u in pl.chunks_mut(16) {
                if u.len() == 16 && u[7] == 0 && (u[0] == 0x20 || u[0] == 0x24) {
                    u[13] = 0;
                    u[15] &= 0x7f;
                }
            }
        }
    }

    const PER_SAMPLE: f64 = 65536.0 / 25.0; // 120 BPM, 48 kHz: 1920 ticks a second

    #[test]
    fn markers_read_as_logic_saved_them() {
        let Some(d) = sample("N60b-flex-time-new-marker") else { return };
        let f = read(&d);
        let s = f.seqs.iter().find(|s| s.id == 0x40000).unwrap();
        assert_eq!(s.markers.len(), 9);
        assert_eq!(s.bytes(), Seq::read_at(&d, 0x40000, 3).unwrap().read);
        // unflexed markers play where their samples are
        let m = s.markers[3];
        assert_eq!((m.src(), m.pos()), (583200, 23328 << 16));
        assert_eq!(s.markers[1].pos() >> 16, 17280, "the marker placed by hand");
        assert_eq!(s.markers[8].src(), 1536004, "the end marker: the region's length");
        assert_eq!(f.tracks.iter().find(|t| t.envi == 0x600000).unwrap().block, MODE_POLY);
    }

    #[test]
    fn flex_on_as_logic_n60a() {
        // N60a's container taken away is the region as it was before Flex (E24's record)
        let Some(l) = sample("N60a-flex-time-on-baseline") else { return };
        let mut s = Seq::read_at(&l, 0x40000, 3).unwrap();
        let logic = s.bytes();
        s.turn_off();
        assert_eq!(s.rest.len(), 96);
        s.turn_on(1536004, PER_SAMPLE);
        assert_eq!(s.bytes(), logic);
        // and from E24 itself: the track's block and the region's sequence as Logic's
        let Some((b, l, o, _)) = edited("E24-groups", "N60a-flex-time-on-baseline", |p| {
            let b = sample("E24-groups").unwrap();
            let envi = envi_of(&b, "Audio 3").unwrap();
            assert_eq!(envi, 0x600000);
            p.flex.track(&b, envi).unwrap().block = MODE_AUTO;
            p.flex.seq(&b, 0x40000, 3).unwrap().turn_on(1536004, PER_SAMPLE);
        }) else { return };
        check(&b, &l, &o, &[k("EvSq", 0x40000, 3), k("Envi", 0x600000, 1)], mask);
    }

    #[test]
    fn marker_drag_as_logic_n60() {
        // N60a -> N60: Logic's drag made the transients markers and moved the first one
        let Some(l) = sample("N60-flex-time-marker-moved") else { return };
        let after = Seq::read_at(&l, 0x40000, 3).unwrap();
        let Some((b, l, o, _)) = edited("N60a-flex-time-on-baseline", "N60-flex-time-marker-moved", |p| {
            let b = sample("N60a-flex-time-on-baseline").unwrap();
            let s = p.flex.seq(&b, 0x40000, 3).unwrap();
            let mut m = after.markers.clone();
            let moved = m[1].pos();
            m[1].set_pos((18412 << 16) | 0xcccc);
            s.markers = m;
            s.move_marker(1, moved);
            p.flex.track(&b, 0x600000).unwrap().block = MODE_POLY;
        }) else { return };
        check(&b, &l, &o, &[k("EvSq", 0x40000, 3), k("Envi", 0x600000, 1)], mask);
    }

    #[test]
    fn flex_pitch_note_as_logic_n61() {
        let Some(l) = sample("N61-flex-pitch-note-plus2") else { return };
        let want = Seq::read_at(&l, 0x40000, 3).unwrap().markers[5].pos();
        let Some((b, l, o, _)) = edited("N61a-flex-pitch-mode-on", "N61-flex-pitch-note-plus2", |p| {
            let b = sample("N61a-flex-pitch-mode-on").unwrap();
            let s = p.flex.seq(&b, 0x40000, 3).unwrap();
            s.markers[5].set_pos(want);
            s.mark_pitch_edited();
        }) else { return };
        check(&b, &l, &o, &[k("EvSq", 0x40000, 3)], mask);
        assert_eq!(want, (0x601f << 16) | 0xcccc);
    }

    #[test]
    fn flex_pitch_offset_as_logic_n61c_n61d() {
        for (after, st) in [("N61c-flex-pitch-note2-plus1", 1.0f32), ("N61d-flex-pitch-note2-plus2", 2.0)] {
            let Some(l) = sample(after) else { return };
            let n = &Seq::read_at(&l, 0x40000, 2).unwrap().markers[2];
            assert_eq!((n.pitch_offset(), n.detected_pitch().round()), (st, 50.0));
            let Some((b, l, o, _)) = edited("N61c-base-flex-pitch-on-4-notes", after, |p| {
                let b = sample("N61c-base-flex-pitch-on-4-notes").unwrap();
                let s = p.flex.seq(&b, 0x40000, 2).unwrap();
                assert_eq!(s.markers.iter().map(|m| m.detected_pitch().round() as i32).collect::<Vec<_>>(), [0, 48, 50, 52, 53, 0], "C3 D3 E3 F3");
                s.markers[2].set_pitch_offset(st);
            }) else { return };
            check(&b, &l, &o, &[k("EvSq", 0x40000, 2)], mask);
        }
    }

    #[test]
    fn untouched_flex_saves_as_read() {
        let Some(d) = sample("N60b-flex-time-new-marker") else { return };
        let f = read(&d);
        assert_eq!(write(&f, &d), d);
    }
}
