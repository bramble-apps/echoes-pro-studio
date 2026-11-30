//! Round-trip writers decoded from Logic's own after-files (batch R8, sample-files N40-N75):
//! each reads its value in `read` and writes it back in `pass` (a writeback pass), only when the
//! value changed.

use crate::chunks::{self, Chunk};
use crate::writeback::{before_of, current, last, Edits};
use crate::Project;

/// Envi payload byte with the track's colour (palette index, N54).
const COLOR: usize = 0xBF - 36;

const CHARACTER: &str = "\"selectedCharacterIdentifier\":\"";

/// The GenM id 0 text (after its 36-byte head: u32 payload size @0, u32 text size @0x1C).
pub(crate) fn genm_text(pl: &[u8]) -> Option<&str> {
    std::str::from_utf8(pl.get(0x24..)?).ok()
}

/// The staff style field of a region MSeq (see RegionExt::staff_style).
fn staff_style_at(pl: &[u8]) -> Option<usize> {
    mseq_at(pl, 0x8E).filter(|&o| o + 4 <= pl.len())
}

/// The names of the project's staff styles (Styl chunks: id >> 16, the u16-length name at
/// payload 38, Logic's own with a leading space).
pub fn staff_styles(live: &[&Chunk]) -> Vec<(u16, String)> {
    live.iter().filter(|c| c.is("Styl")).filter_map(|c| Some(((c.id >> 16) as u16, chunks::short_string(c.payload, 38)?.trim().to_string()))).collect()
}

/// A Score text object (N66 "Hello"): a 4-unit 0x70 record, kind byte 12 = 0x3C, the text in
/// the fourth unit's bytes 0-6 backwards (byte 6 the first letter; byte 7 0x88).
pub fn score_text(r: &crate::events::Record) -> Option<(u32, String)> {
    if r.kind != 0x70 || r.units() != 4 || r.u8_at(12) != 0x3C || r.u8_at(55) != 0x88 {
        return None;
    }
    let t: String = (48..55).rev().map(|i| r.u8_at(i)).take_while(|b| *b != 0).map(|b| b as char).collect();
    Some((r.pos.saturating_sub(crate::events::REGION_ONE), t))
}

fn score_text_record(pos: u32, text: &str) -> Vec<u8> {
    let mut b = vec![0u8; 64];
    b[0] = 0x70;
    b[4..8].copy_from_slice(&pos.to_le_bytes());
    b[12] = 0x3C;
    b[15] = 0x01;
    // (N66: above the staff, -25; then 13; the style word 0x13C)
    b[20..22].copy_from_slice(&(-25i16).to_le_bytes());
    b[23] = 0x88;
    b[30] = 0x0D;
    b[32..34].copy_from_slice(&0x13Cu16.to_le_bytes());
    b[39] = 0x88;
    for (k, ch) in text.bytes().take(7).enumerate() {
        b[54 - k] = ch;
    }
    b[55] = 0x88;
    b
}

pub fn read(live: &[&Chunk], p: &mut Project) {
    for r in p.tracks.iter_mut().flat_map(|t| t.regions.iter_mut()).filter(|r| r.audio.is_none()) {
        let Some(seq) = r.source.and_then(|s| s.seq) else { continue };
        if let Some(ev) = live.iter().filter(|c| c.is("EvSq") && c.id == seq).last() {
            r.ext.score_texts = crate::events::records(ev.payload).iter().filter_map(score_text).map(|(t, s)| (t + r.start, s)).collect();
        }
        if let Some(c) = live.iter().filter(|c| c.is("MSeq") && c.id == seq && c.layout_known()).last() {
            if let Some(o) = staff_style_at(c.payload).filter(|&o| c.payload[o] == 0x0B && c.payload[o + 1] == 0x54) {
                r.ext.staff_style = Some(u16::from_le_bytes([c.payload[o + 2], c.payload[o + 3]]));
            }
        }
    }
    if let Some(text) = live.iter().filter(|c| c.is("GenM") && c.id == 0).last().and_then(|c| genm_text(c.payload)) {
        if let Some(at) = text.find(CHARACTER) {
            let rest = &text[at + CHARACTER.len()..];
            let style = rest[..rest.find('"').unwrap_or(0)].to_string();
            if let Some(t) = p.tracks.iter_mut().find(|t| t.kind == crate::TrackKind::Drummer) {
                t.extra.drummer_style = Some(style);
            }
        }
    }
    crate::drumpreset::read(live, p);
    crate::chordtrack::read(live, p);
    crate::smartmap::read(live, p);
    // (the strips in mixer::read's order, as writeback::strip_chunks finds them)
    let named: std::collections::HashSet<[u8; 16]> = crate::mixer::track_strip_uuids(live).into_values().collect();
    let strips: Vec<&&Chunk> = live.iter().filter(|c| c.is("AuCO") && c.layout_known() && crate::mixer::strip_shown(c.raw, &named)).collect();
    for k in 0..p.tracks.len() {
        if p.tracks[k].kind != crate::TrackKind::Audio {
            continue;
        }
        if let Some(c) = p.mixer.track_strip.get(k).copied().flatten().and_then(|s| strips.get(s)).filter(|c| c.raw.len() > 0xEC) {
            p.tracks[k].extra.input = Some((c.raw[0xE6], c.raw[0xE8]));
        }
    }
    for t in p.tracks.iter_mut() {
        if let Some(c) = live.iter().filter(|c| c.is("Envi") && c.layout_known() && c.id >> 16 == t.channel && t.channel != 0 && chunks::short_string(c.payload, 158).is_some()).last() {
            t.extra.color = c.payload.get(COLOR).copied();
        }
    }
}

/// A MIDI region's MSeq: its length @0x80 and start @0x124 (ticks from bar 1), as Logic's
/// N45-N48 (a new region's copied MSeq gets them in save.rs).
pub fn set_region_span(pl: &mut [u8], start: u32, length: u32) {
    let (Some(l), Some(s)) = (mseq_at(pl, 0x80), mseq_at(pl, 0x124)) else { return };
    if s + 4 <= pl.len() {
        pl[l..l + 4].copy_from_slice(&length.to_le_bytes());
        pl[s..s + 4].copy_from_slice(&start.to_le_bytes());
    }
}

/// A region MSeq field's payload offset: `chunk_off` is where it sits (header included) with a
/// 14-letter name ("Deluxe Classic", as in every sample it was decoded from); the fields after
/// the name (u16 length + text at payload 16) move with its length (the Mac's S02-v2: "Scratch").
/// The name takes an even number of bytes (an odd one is padded with a 0: Logic's N69 "MIDI
/// Region" has its length at 0x7E, "*Automation" its row at 0x116; the Mac's S02-v3 "Scratch"
/// read its length one byte later than written).
pub fn mseq_at(pl: &[u8], chunk_off: usize) -> Option<usize> {
    let n = u16::from_le_bytes(pl.get(16..18)?.try_into().ok()?) as usize;
    (chunk_off + n + (n & 1)).checked_sub(36 + 14).filter(|&o| o < pl.len())
}

/// A region MSeq with its name (u16 length + text at payload 16, padded to an even length as
/// Logic writes it; see `mseq_at`) replaced; the fields after it move along.
pub fn set_mseq_name(pl: &[u8], text: &str) -> Option<Vec<u8>> {
    let n = u16::from_le_bytes(pl.get(16..18)?.try_into().ok()?) as usize;
    let end = 18 + n + (n & 1);
    pl.get(18..end)?;
    let mut out = pl[..16].to_vec();
    out.extend_from_slice(&(text.len() as u16).to_le_bytes());
    out.extend_from_slice(text.as_bytes());
    if text.len() & 1 == 1 {
        out.push(0);
    }
    out.extend_from_slice(&pl[end..]);
    Some(out)
}

/// The u32 at a region MSeq field (see `mseq_at`).
pub fn mseq_u32(pl: &[u8], chunk_off: usize) -> Option<u32> {
    let o = mseq_at(pl, chunk_off)?;
    Some(u32::from_le_bytes(pl.get(o..o + 4)?.try_into().ok()?))
}

pub(crate) fn pass(p: &Project, before: &Project, data: &[u8], chunks: &[Chunk], e: &mut Edits, left: &mut Vec<String>) {
    signatures(p, before, data, chunks, e, left);
    drummer_style(p, before, chunks, e, left);
    crate::drumpreset::pass(p, before, chunks, e, left);
    crate::chordtrack::pass(p, before, chunks, e, left);
    crate::smartmap::pass(p, before, chunks, e, left);
    let objs = crate::writeback::strip_chunks(chunks);
    for t in &p.tracks {
        let Some(b) = before_of(before, t) else { continue };
        let Some((kind, n)) = t.extra.input.filter(|i| Some(*i) != before.tracks[b].extra.input) else { continue };
        let strip = before.mixer.track_strip.get(b).copied().flatten().and_then(|s| objs.get(s).copied()).filter(|_| objs.len() == before.mixer.strips.len());
        if let Some(i) = strip.filter(|&i| chunks[i].raw.len() > 0xEC) {
            // (N71: Logic writes @0x82 with the input: the input's number for a hardware input;
            // N14's Bus 2 has 3, so a bus's number + 2)
            let mut pl = current(e, chunks, i).to_vec();
            pl[0xE6 - 36] = kind;
            pl[0xE8 - 36] = n;
            pl[0x82 - 36] = if kind == 5 { n + 2 } else { n };
            e.payload.insert(i, pl);
        } else {
            left.push(format!("input of “{}”", t.name));
        }
    }
    let was: std::collections::HashMap<crate::project::Source, &crate::project::Region> = before.tracks.iter().flat_map(|t| t.regions.iter()).filter_map(|r| Some((r.source?, r))).collect();
    for r in p.tracks.iter().flat_map(|t| t.regions.iter()).filter(|r| r.audio.is_none()) {
        let (Some(s), Some(seq)) = (r.source, r.source.and_then(|s| s.seq)) else { continue };
        let Some(old) = was.get(&s) else { continue };
        if r.ext.score_texts != old.ext.score_texts {
            if let Some(i) = (0..chunks.len()).filter(|&i| chunks[i].is("EvSq") && chunks[i].id == seq).last() {
                let pl = current(e, chunks, i).to_vec();
                let mut recs: Vec<(u32, Vec<u8>)> = crate::events::records(&pl).into_iter().filter(|x| score_text(x).is_none()).map(|x| (x.pos, x.bytes)).collect();
                for (t, s) in &r.ext.score_texts {
                    let pos = (t + crate::events::REGION_ONE).saturating_sub(r.start);
                    recs.push((pos, score_text_record(pos, s)));
                }
                // (N66: a text before a note at the same position)
                recs.sort_by_key(|x| (x.0, x.1[0] & 0xF0 == 0x90));
                let mut out: Vec<u8> = recs.into_iter().flat_map(|x| x.1).collect();
                out.extend(crate::writeback::end_unit(&pl));
                e.payload.insert(i, out);
            }
        }
        if let Some(style) = r.ext.staff_style.filter(|st| Some(*st) != old.ext.staff_style) {
            if let Some(i) = last(chunks, "MSeq", |c| c.id == seq && c.layout_known()) {
                let mut pl = current(e, chunks, i).to_vec();
                if let Some(o) = staff_style_at(&pl) {
                    pl[o] = 0x0B;
                    pl[o + 1] = 0x54;
                    pl[o + 2..o + 4].copy_from_slice(&style.to_le_bytes());
                    e.payload.insert(i, pl);
                }
            }
        }
        if (old.start, old.length) == (r.start, r.length) {
            continue;
        }
        if let Some(i) = last(chunks, "MSeq", |c| c.id == seq && c.layout_known() && mseq_u32(c.payload, 0x80).is_some_and(|l| l > 0)) {
            let mut pl = current(e, chunks, i).to_vec();
            set_region_span(&mut pl, r.start, r.length);
            e.payload.insert(i, pl);
        }
    }
    for t in &p.tracks {
        let Some(b) = before_of(before, t) else { continue };
        let Some(color) = t.extra.color.filter(|c| Some(*c) != before.tracks[b].extra.color) else { continue };
        if let Some(i) = last(chunks, "Envi", |c| c.id >> 16 == t.channel && chunks::short_string(c.payload, 158).is_some()) {
            let mut pl = current(e, chunks, i).to_vec();
            if let Some(x) = pl.get_mut(COLOR) {
                *x = color;
                e.payload.insert(i, pl);
            }
        }
    }
}

/// Time signature changes after bar 1 (N42): a 3-unit 0x30 record each in the global list (EvSq
/// id 0, index 1), after the song's own: pos (events' bar 1 = 38400), byte 11 the denominator's
/// power of 2, byte 12 the numerator; second unit (0x88) the bar index from 0 and the pos again.
fn signatures(p: &Project, before: &Project, _data: &[u8], chunks: &[Chunk], e: &mut Edits, left: &mut Vec<String>) {
    let norm = |v: &[(u32, u8, u8)]| {
        let mut v = v.to_vec();
        v.sort_by_key(|s| s.0);
        v.retain(|s| s.0 > 0);
        v
    };
    let now = norm(&p.global.signatures);
    if now == norm(&before.global.signatures) {
        return;
    }
    let Some(i) = (0..chunks.len()).find(|&i| chunks[i].is("EvSq") && chunks[i].id == 0 && chunks[i].index == 1 && crate::writeback::not_undo(&chunks[i])) else {
        left.push("time signature changes (no signature list)".into());
        return;
    };
    let pl = current(e, chunks, i).to_vec();
    let recs = crate::events::records(&pl);
    let mut out: Vec<(u32, Vec<u8>)> = Vec::new();
    let mut first = true;
    for r in &recs {
        if r.kind == 0x30 && !first {
            continue;
        }
        if r.kind == 0x30 {
            first = false;
        }
        out.push((r.pos, r.bytes.clone()));
    }
    let (mut tick, mut bar, mut sig) = (0u32, 0u32, p.signature);
    for &(b, n, d) in &now {
        while bar < b {
            tick += crate::project::bar_ticks(sig);
            bar += 1;
        }
        sig = (n, d);
        let pos = tick + crate::events::EVENT_BAR_ONE;
        let mut rec = vec![0u8; 48];
        rec[0] = 0x30;
        rec[4..8].copy_from_slice(&pos.to_le_bytes());
        rec[11] = (d.max(1) as u32).trailing_zeros() as u8;
        rec[12] = n;
        rec[16] = 0x30;
        rec[23] = 0x88;
        rec[24..28].copy_from_slice(&b.to_le_bytes());
        rec[28..32].copy_from_slice(&pos.to_le_bytes());
        rec[39] = 0x88;
        out.push((pos, rec));
    }
    out.sort_by_key(|x| x.0);
    let mut bytes: Vec<u8> = out.into_iter().flat_map(|x| x.1).collect();
    bytes.extend(crate::writeback::end_unit(&pl));
    e.payload.insert(i, bytes);
}

/// A plug-in unit whose settings were changed from its defaults (N73-N75): Logic flags it (payload
/// 0xBB − 36, bit 4), puts a second copy of the state block (its u32 size, then the whole block
/// from its own size word on) in place of the unit's last u32.
/// Later edits: both copies carry the values. `at`: the first block's GAMETSPP tag.
pub fn edited_state(pl: &mut Vec<u8>, at: usize) {
    const FLAG: usize = 0xBB - 36;
    if at < 12 || pl.len() < FLAG + 1 {
        return;
    }
    let start = at - 12;
    let size = u32::from_le_bytes(pl[start..start + 4].try_into().unwrap()) as usize;
    if size < 28 || start + size > pl.len() {
        return;
    }
    let block = pl[start..start + size].to_vec();
    if pl[FLAG] & 0x10 == 0 {
        pl[FLAG] |= 0x10;
        let end = pl.len() - 4;
        let mut copy = (size as u32).to_le_bytes().to_vec();
        copy.extend(&block);
        pl.splice(end.., copy);
    } else if let Some(second) = pl.windows(8).skip(start + size).position(|w| w == b"GAMETSPP").map(|k| k + start + size) {
        // (the copy: its floats as the first block's)
        let (from, to) = (at + 16, second + 16);
        let len = (size - 28).min(pl.len().saturating_sub(to));
        let vals = pl[from..from + len].to_vec();
        pl[to..to + len].copy_from_slice(&vals);
    }
}

/// A Drummer's Session Player style changed (N63, Change Patch off): GenM id 0 names the new
/// character and keeps the kit ("keepDrumKitWhenChangingDrummer":true); its sizes follow. The
/// region's notes stay as they are (Logic regenerates them; Studio's own pattern isn't Logic's).
fn drummer_style(p: &Project, before: &Project, chunks: &[Chunk], e: &mut Edits, left: &mut Vec<String>) {
    for t in &p.tracks {
        let Some(b) = before_of(before, t) else { continue };
        let (Some(now), Some(was)) = (&t.extra.drummer_style, &before.tracks[b].extra.drummer_style) else { continue };
        if now == was {
            continue;
        }
        let Some(i) = last(chunks, "GenM", |c| c.id == 0) else {
            left.push(format!("Session Player style of “{}”", t.name));
            continue;
        };
        let pl = current(e, chunks, i).to_vec();
        let Some(text) = genm_text(&pl) else { continue };
        let text = text.replacen(&format!("{CHARACTER}{was}\""), &format!("{CHARACTER}{now}\""), 1).replacen("\"keepDrumKitWhenChangingDrummer\":false", "\"keepDrumKitWhenChangingDrummer\":true", 1);
        e.payload.insert(i, genm_with_text(&pl, &text));
        // (the Mac's W63: the Session Player editor reads the style from the region's own
        // generator memento, GenM kind 0x17 with u32 @12 = the region's sequence >> 16, N63)
        for seq in t.regions.iter().filter_map(|r| r.source.and_then(|s| s.seq)) {
            let Some(g) = last(chunks, "GenM", |c| c.payload.len() > 0x24 && c.payload[8] == 0x17 && u32::from_le_bytes(c.payload[12..16].try_into().unwrap()) == seq >> 16) else { continue };
            let pl = current(e, chunks, g).to_vec();
            if let Some(text) = genm_text(&pl).map(|x| memento_style(x, was, now)) {
                e.payload.insert(g, genm_with_text(&pl, &text));
            }
        }
    }
}

/// A GenM payload with its text replaced (u32 @0 the payload size, @0x1C the text size).
pub(crate) fn genm_with_text(pl: &[u8], text: &str) -> Vec<u8> {
    let mut out = pl[..0x24].to_vec();
    out.extend(text.as_bytes());
    let n = out.len() as u32;
    out[0..4].copy_from_slice(&n.to_le_bytes());
    out[0x1C..0x20].copy_from_slice(&(text.len() as u32).to_le_bytes());
    out
}

/// Each style's factory preset Logic picks with it (N6x / N63; others not known yet).
const STYLE_PRESETS: &[(&str, &str)] = &[("Acoustic Drummer - Pop Rock", "Half-pipe"), ("Acoustic Drummer - Retro Rock", "AM Gold")];

/// A region's generator memento with the character `was` -> `now`: its character identifiers and,
/// when `now`'s factory preset is known, the preset's names and identifiers (N63; the preset's
/// parameter values stay the old one's: Logic's own aren't known).
pub fn memento_style(text: &str, was: &str, now: &str) -> String {
    let mut t = text.to_string();
    let old = text.find("\"PresetIdentifier\":\"").map(|a| &text[a + 20..]).and_then(|r| r.find(".dpst").map(|e| r[..e].to_string()));
    if let (Some(old), Some(new)) = (old, STYLE_PRESETS.iter().find(|s| s.0 == now).map(|s| s.1)) {
        t = t.replace(&format!("{was} - {old}.dpst"), &format!("{now} - {new}.dpst")).replace(&format!("\"Name\":\"{old}\""), &format!("\"Name\":\"{new}\"")).replace(&format!("\"{old}.dpst\""), &format!("\"{new}.dpst\""));
    }
    t.replace(&format!("\"{was}\""), &format!("\"{now}\""))
}
