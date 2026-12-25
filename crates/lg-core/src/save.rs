//! Saving back into Logic's own file: the original ProjectData with the edited parts rewritten,
//! everything else byte for byte as Logic wrote it.
//!
//! What's written: each region's notes (its event list rebuilt from its original records:
//! non-note records kept, notes written into copies of Logic's own note records, all in time
//! order, the end marker last); regions moved or deleted (their placement records in their
//! folder's event list) with their Region inspector values (Loop, Velocity, Transpose; audio
//! fades); regions made here: copies as new MSeq / Trak / EvSq chunks modelled on their
//! original, new MIDI regions modelled on one of the track's (or any) MIDI region, new audio
//! regions (recordings, imports) as AuRg (and AuFl for a new file) modelled on the project's own.
//! Then writeback.rs writes names, the mixer, plug-in settings, signature, key, tempo changes
//! and markers. What can't be written is listed (`unsaved`, `unsaved_automation`, `left_out`).

use std::collections::{BTreeMap, HashMap, HashSet};

use crate::chunks::{self, Chunk};
use crate::events::{self, Record, BAR_ONE};
use crate::project::{self, Project, Source};

#[derive(Debug, Default)]
pub struct Saved {
    pub data: Vec<u8>,
    /// Regions that couldn't be written (made in Bramble): their names.
    pub unsaved: Vec<String>,
    /// Automation that couldn't be written: tracks made here (no automation sequence of their
    /// own yet), plug-in parameter lanes, curves (Logic's curve bytes aren't decoded).
    pub unsaved_automation: Vec<String>,
    /// Everything else Save couldn't write (writeback.rs): new tracks, plug-in choices…
    pub left_out: Vec<String>,
    /// Tracks made here that are now in the file: (track index, channel object, row); the app
    /// gives them to its tracks so the next save finds them.
    pub channels: Vec<(usize, u32, u32)>,
}

/// Each track's automation sequence (EvSq id) by channel object: the "Track Automation Root
/// Folder" places one "*Automation" sequence per channel.
fn automation_sequences(chunks: &[Chunk]) -> HashMap<u32, u32> {
    let mut out = HashMap::new();
    let folder = chunks.iter().filter(|c| !c.is("USEl") && !c.is("UStk") && c.is("MSeq") && c.layout_known() && chunks::short_string(c.payload, 16).as_deref() == Some("Track Automation Root Folder")).map(|c| c.id).last();
    let Some(f) = folder else { return out };
    let Some(fe) = chunks.iter().filter(|c| c.is("EvSq") && c.id == f).last() else { return out };
    for pl in events::records(fe.payload).iter().filter_map(events::placement) {
        if let Some(seq) = pl.sequence.map(|s| s << 16) {
            out.entry(pl.channel).or_insert(seq);
        }
    }
    out
}

/// Song positions (ticks from bar 1) as positions inside a region starting at `start`
/// (events::REGION_ONE = the region's start).
fn in_region(notes: &[events::Note], start: u32) -> Vec<events::Note> {
    notes.iter().map(|n| events::Note { pos: (n.pos as i64 - start as i64 + events::REGION_ONE as i64).max(0) as u32, ..*n }).collect()
}

/// A note record from a template (Logic's own record for that note, or the region's first, or a
/// plain 2-unit one), with the note's values written in (`n.pos` already inside the region).
fn note_record(template: Option<&Record>, n: &events::Note) -> Vec<u8> {
    let mut b = match template {
        // (a template whose second unit is the 0x89 length unit: old files' notes may carry others)
        Some(t) if t.bytes.len() >= 32 && t.bytes[23] == 0x89 => t.bytes.clone(),
        _ => {
            let mut b = vec![0u8; 32];
            b[23] = 0x89;
            b[16] = 0x40;
            // (Logic's own notes: 01 here, 80 on the selected one)
            b[15] = 0x01;
            b
        }
    };
    b[0] = 0x90 | (n.channel & 0x0F);
    let pos = n.pos.to_le_bytes();
    b[4..7].copy_from_slice(&pos[..3]);
    b[7] = pos[3] & 0x7F;
    b[11] = n.velocity;
    b[12] = n.pitch;
    b[28..32].copy_from_slice(&n.len.to_le_bytes());
    b
}

/// A region's event list with `notes` (positions inside the region: `in_region`) in place of its
/// original notes.
fn rebuild_notes(payload: &[u8], notes: &[events::Note]) -> Vec<u8> {
    let records = events::records(payload);
    let end: Vec<u8> = payload.chunks_exact(16).rev().find(|u| u[0] == 0xF1).map(|u| u.to_vec()).unwrap_or_else(|| {
        let mut u = vec![0u8; 16];
        u[0] = 0xF1;
        u[4..8].copy_from_slice(&events::END.to_le_bytes());
        u
    });
    let orig_notes: Vec<&Record> = records.iter().filter(|r| events::note(r).is_some()).collect();
    let mut out: Vec<(u32, Vec<u8>)> = records.iter().filter(|r| events::note(r).is_none()).map(|r| (r.pos, r.bytes.clone())).collect();
    for (i, n) in notes.iter().enumerate() {
        let t = orig_notes.get(i).or(orig_notes.first()).copied();
        out.push((n.pos, note_record(t, n)));
    }
    out.sort_by_key(|(p, _)| *p);
    let mut bytes: Vec<u8> = out.into_iter().flat_map(|(_, b)| b).collect();
    bytes.extend_from_slice(&end);
    bytes
}

/// A folder's event list with its placements moved (to `moved[(pos, seq)]`) or removed.
fn rebuild_placements(payload: &[u8], moved: &HashMap<(u32, Option<u32>, u32), u32>, removed: &HashSet<(u32, Option<u32>, u32)>, props: &HashMap<(u32, Option<u32>, u32), project::RegionProps>) -> Vec<u8> {
    let records = events::records(payload);
    let end: Vec<u8> = payload.chunks_exact(16).rev().find(|u| u[0] == 0xF1).map(|u| u.to_vec()).unwrap_or_default();
    let mut out: Vec<(u32, Vec<u8>)> = Vec::new();
    for r in records {
        let mut bytes = r.bytes.clone();
        let mut pos = r.pos;
        if let Some(pl) = events::placement(&r) {
            let seq = pl.sequence.map(|s| s << 16);
            let key = (pl.pos, seq, pl.audio_region);
            if removed.contains(&key) {
                continue;
            }
            if let Some(&to) = moved.get(&key) {
                pos = to;
                let b = to.to_le_bytes();
                bytes[4..7].copy_from_slice(&b[..3]);
                bytes[7] = b[3] & 0x7F;
            }
            if let Some(pr) = props.get(&key) {
                set_props(&mut bytes, pr);
            }
        }
        out.push((pos, bytes));
    }
    out.sort_by_key(|(p, _)| *p);
    let mut bytes: Vec<u8> = out.into_iter().flat_map(|(_, b)| b).collect();
    bytes.extend_from_slice(&end);
    bytes
}

fn set_props(b: &mut [u8], pr: &project::RegionProps) {
    events::set_region_props(b, pr.looped, pr.velocity, pr.transpose, pr.fade_in, pr.fade_out);
    events::set_region_gain(b, pr.gain);
    events::set_fade_types(b, pr.fade_types);
}

/// The Region inspector values a placement record keeps.
fn kept_props(pr: &project::RegionProps) -> (bool, i8, i8, (u16, i8), (u16, i8), i8, (u8, u8)) {
    (pr.looped, pr.velocity, pr.transpose, pr.fade_in, pr.fade_out, pr.gain, pr.fade_types)
}

/// A read MIDI region to model a new one on: one of the track's own, else any in the top folder.
fn midi_model(before: &Project, channel: u32) -> Option<Source> {
    let all = || before.tracks.iter().flat_map(|t| t.regions.iter().map(move |r| (t, r))).filter(|(_, r)| r.audio.is_none()).filter_map(|(t, r)| Some((t.channel, r.source?))).filter(|(_, s)| s.seq.is_some());
    all().find(|(c, s)| *c == channel && s.folder == 0x40000).or_else(|| all().find(|(_, s)| s.folder == 0x40000)).map(|x| x.1)
}

/// An event list with only its end marker.
fn only_end(payload: &[u8]) -> Vec<u8> {
    payload.chunks_exact(16).rev().find(|u| u[0] == 0xF1).map(|u| u.to_vec()).unwrap_or_default()
}

/// A WAV file's format: (frames, rate, channels, bits, data offset).
fn wav_format(path: &std::path::Path) -> Option<(u32, u32, u16, u16, u32)> {
    let b = std::fs::read(path).ok()?;
    if b.len() < 12 || &b[..4] != b"RIFF" || &b[8..12] != b"WAVE" {
        return None;
    }
    let (mut rate, mut ch, mut bits) = (0u32, 0u16, 0u16);
    let mut p = 12;
    while p + 8 <= b.len() {
        let size = u32::from_le_bytes(b[p + 4..p + 8].try_into().ok()?) as usize;
        if &b[p..p + 4] == b"fmt " && p + 24 <= b.len() {
            ch = u16::from_le_bytes(b[p + 10..p + 12].try_into().ok()?);
            rate = u32::from_le_bytes(b[p + 12..p + 16].try_into().ok()?);
            bits = u16::from_le_bytes(b[p + 22..p + 24].try_into().ok()?);
        }
        if &b[p..p + 4] == b"data" && ch > 0 && bits > 0 {
            let frames = size / (ch as usize * bits.div_ceil(8) as usize);
            return Some((frames as u32, rate, ch, bits, (p + 8) as u32));
        }
        p += 8 + size + (size & 1);
    }
    None
}

/// New audio regions (recordings, imports, copies): an AuRg each (and an AuFl for a file the
/// project doesn't have yet), modelled on the project's own, and a placement modelled on one
/// of its audio placements. Without a model (no audio in the project yet) they're listed.
fn new_audio_regions(p: &Project, chunks: &[Chunk], before: &Project, regions: &[(&project::Region, (u32, u32))], after: &mut HashMap<usize, Vec<Vec<u8>>>, placements: &mut HashMap<u32, Vec<(u32, Vec<u8>)>>, file_uses: &mut HashMap<usize, u32>, unsaved: &mut Vec<String>) {
    if regions.is_empty() {
        return;
    }
    let live = |c: &&Chunk| !c.is("USEl") && !c.is("UStk");
    let idx_of = |tag: &str| -> Vec<usize> { (0..chunks.len()).filter(|&i| chunks[i].is(tag) && chunks[i].layout_known() && live(&&chunks[i])).collect() };
    let (files, aurgs) = (idx_of("AuFl"), idx_of("AuRg"));
    // a placement to copy: an audio region's record in its folder
    let model = before.tracks.iter().flat_map(|t| t.regions.iter()).filter(|r| r.audio.is_some()).find_map(|r| {
        let s = r.source?;
        let ev = chunks.iter().filter(|c| c.is("EvSq") && c.id == s.folder).last()?;
        events::records(ev.payload).into_iter().find(|x| x.kind == 0x24 && x.pos == s.pos).map(|x| (s.folder, x.bytes))
    });
    let (Some(&model_file), Some(&model_rg), Some((folder, model_pl))) = (files.last(), aurgs.last(), model) else {
        unsaved.extend(regions.iter().map(|(r, _)| r.name.clone()));
        return;
    };
    // (files and regions by the placement's numbers: header id >> 16, AuRg u32 @12 >> 16)
    let mut ids: HashMap<String, u32> = files.iter().filter_map(|&i| Some((project::audio_file_name(chunks[i].payload)?, chunks[i].id >> 16))).collect();
    let mut next_file = files.iter().map(|&i| chunks[i].id >> 16).max().unwrap_or(0) + 4;
    let mut next_index: HashMap<u32, u32> = HashMap::new();
    for &i in &aurgs {
        let n = next_index.entry(chunks[i].id >> 16).or_insert(0);
        *n = (*n).max((chunks[i].u32_at(12).unwrap_or(0) >> 16) + 1);
    }
    let mut rates: HashMap<u32, u32> = files.iter().filter_map(|&i| Some((chunks[i].id >> 16, project::audio_file_format(chunks[i].payload)?.1))).collect();
    let mut frames_of: HashMap<u32, u32> = files.iter().filter_map(|&i| Some((chunks[i].id >> 16, project::audio_file_format(chunks[i].payload)?.0))).collect();
    for (k, (r, (channel, row))) in regions.iter().enumerate() {
        let Some(a) = &r.audio else { continue };
        let name = a.file.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        // the file: the project's, else a new AuFl after the last AuRg
        let file = match ids.get(&name) {
            Some(&f) => {
                // (the file's region count, in its AuFl, goes up as in Logic's own copy, N32)
                if let Some(&i) = files.iter().find(|&&i| chunks[i].id >> 16 == f) {
                    *file_uses.entry(i).or_insert(0) += 1;
                }
                f
            }
            None => {
                let Some((frames, rate, ch, bits, data_at)) = wav_format(&a.file) else {
                    unsaved.push(format!("{} (only WAV files are written)", r.name));
                    continue;
                };
                let m = &chunks[model_file];
                let n = u16::from_le_bytes([m.payload[8], m.payload[9]]) as usize;
                let rest = &m.payload[10 + 2 * n..];
                let mut pl = m.payload[..8].to_vec();
                let units: Vec<u16> = name.encode_utf16().collect();
                pl.extend_from_slice(&(units.len() as u16).to_le_bytes());
                for u in &units {
                    pl.extend_from_slice(&u.to_le_bytes());
                }
                let e = pl.len();
                pl.extend_from_slice(rest);
                if pl.len() < e + 484 {
                    unsaved.push(r.name.clone());
                    continue;
                }
                pl[e + 456..e + 460].copy_from_slice(b"EVAW");
                pl[e + 464..e + 468].copy_from_slice(&data_at.to_le_bytes());
                pl[e + 468..e + 472].copy_from_slice(&frames.to_le_bytes());
                pl[e + 476..e + 480].copy_from_slice(&rate.to_le_bytes());
                pl[e + 480..e + 482].copy_from_slice(&ch.to_le_bytes());
                pl[e + 482..e + 484].copy_from_slice(&bits.to_le_bytes());
                let id = next_file;
                next_file += 4;
                after.entry(*aurgs.last().unwrap_or(&model_rg)).or_default().push(chunk_like(m.raw, id << 16, None, pl));
                ids.insert(name.clone(), id);
                rates.insert(id, rate);
                frames_of.insert(id, frames);
                id
            }
        };
        // the region: a copy of an AuRg (the file's own if it has one), its window and name
        let model_r = aurgs.iter().rev().copied().find(|&i| chunks[i].id >> 16 == file).unwrap_or(model_rg);
        let m = &chunks[model_r];
        let index = *next_index.get(&file).unwrap_or(&0);
        next_index.insert(file, index + 1);
        let mut pl = m.payload.to_vec();
        if pl.len() < 0x32 {
            unsaved.push(r.name.clone());
            continue;
        }
        let rate = rates.get(&file).copied().unwrap_or(p.sample_rate.max(1));
        let samples = (r.length as f64 / events::PPQ as f64 * 60.0 / p.tempo.max(1.0) * rate as f64).round() as u32;
        let (off, samples) = crate::writeback::audio_window(r.props.audio_offset, samples, frames_of.get(&file).copied().unwrap_or(0));
        pl[6..10].copy_from_slice(&off.to_le_bytes());
        pl[0x16..0x1A].copy_from_slice(&samples.to_le_bytes());
        // its own UUID (a copy keeping the model's is hidden by Logic) and region number
        if let Some(u) = crate::writeback::aurg_uuid_at(&pl) {
            let seed = (r.start as u64) << 24 ^ (file as u64) << 16 ^ index as u64 ^ (k as u64) << 40 ^ r.name.bytes().fold(0u64, |h, b| h.wrapping_mul(131).wrapping_add(b as u64));
            pl[u..u + 16].copy_from_slice(&crate::writeback::fresh_uuid(seed));
        }
        // (its per-object stamp, @0x2A: made different from the model's)
        let stamp = (r.start as u64) << 20 ^ (k as u64 + 1).wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ index as u64;
        for (j, b) in pl[0x2A..0x32].iter_mut().enumerate() {
            *b ^= (stamp >> (8 * j)) as u8 | 1;
        }
        if let Some(off) = (0..pl.len().saturating_sub(4).min(160)).find(|&o| {
            let n = u16::from_le_bytes([pl[o], pl[o + 1]]) as usize;
            (2..=200).contains(&n) && pl.get(o + 2..o + 2 + n).is_some_and(|s| s.iter().all(|b| (0x20..0x7f).contains(b)))
        }) {
            if let Some(n) = crate::writeback::set_short_string(&pl, off, &r.name) {
                pl = n;
            }
        }
        // (not for a copy: Logic's own, N32, leaves the copied 0 there)
        if let Some(at) = pl.len().checked_sub(crate::writeback::AURG_INDEX_FROM_END).filter(|_| r.origin.is_none()) {
            if crate::writeback::aurg_uuid_at(&pl).is_some() {
                pl[at..at + 2].copy_from_slice(&(index as u16).to_le_bytes());
            }
        }
        let anchor = if aurgs.iter().any(|&i| chunks[i].id >> 16 == file) { model_r } else { *aurgs.last().unwrap_or(&model_rg) };
        after.entry(anchor).or_default().push(chunk_like(m.raw, file << 16, Some(index << 16), pl));
        // the placement
        let mut b = model_pl.clone();
        let pos = (r.start + BAR_ONE).to_le_bytes();
        b[2] = 0;
        b[3] = 0;
        b[4..7].copy_from_slice(&pos[..3]);
        b[7] = pos[3] & 0x7F;
        b[16..20].copy_from_slice(&channel.to_le_bytes());
        b[20..22].copy_from_slice(&(*row as u16).to_le_bytes());
        b[40..44].copy_from_slice(&index.to_le_bytes());
        b[44..48].copy_from_slice(&file.to_le_bytes());
        set_props(&mut b, &r.props);
        placements.entry(folder).or_default().push((r.start + BAR_ONE, b));
    }
}

/// An AuFl (whole chunk) with `n` more regions counted: the u32 52 bytes after its "EVAW"
/// (Logic's own N32 copy: 1 -> 2).
fn aufl_with_more_regions(raw: &[u8], n: u32) -> Option<Vec<u8>> {
    let at = raw.windows(4).position(|w| w == b"EVAW")? + 52;
    let mut v = raw.to_vec();
    let old = u32::from_le_bytes(v.get(at..at + 4)?.try_into().ok()?);
    v[at..at + 4].copy_from_slice(&(old + n).to_le_bytes());
    Some(v)
}

/// A chunk like `raw` (its header) with another id (and the u32 @12), and this payload.
fn chunk_like(raw: &[u8], id: u32, at12: Option<u32>, payload: Vec<u8>) -> Vec<u8> {
    let mut h = raw[..36].to_vec();
    h[8..12].copy_from_slice(&id.to_le_bytes());
    if let Some(v) = at12 {
        h[12..16].copy_from_slice(&v.to_le_bytes());
    }
    h[28..36].copy_from_slice(&(payload.len() as u64).to_le_bytes());
    h.extend(payload);
    h
}

/// The project written into `original` (the ProjectData it was read from). Tracks made here
/// (software instrument, audio) are added to the file first (newtrack.rs), and the tracks put
/// in the project's order; `Saved::channels` gives the new tracks' channel objects and rows.
pub fn save(p: &Project, original: &[u8]) -> Result<Saved, chunks::Error> {
    let (grown, mapped, channels, mut left) = add_tracks(p, original);
    let mut saved = save_into(mapped.as_ref().unwrap_or(p), grown.as_deref().unwrap_or(original))?;
    saved.channels = channels;
    left.append(&mut saved.left_out);
    saved.left_out = left;
    saved.data = crate::flexrec::write(&p.flex, &saved.data);
    let (d, mut l) = crate::takerec::write(&p.take_recs, &saved.data);
    saved.data = d;
    saved.left_out.append(&mut l);
    Ok(saved)
}

/// The project's new tracks put into `original` and the tracks in the project's order: the new
/// bytes and the project with the new tracks' channel objects and rows (None: nothing to do),
/// those (track index, channel, row), and what couldn't be done.
fn add_tracks(p: &Project, original: &[u8]) -> (Option<Vec<u8>>, Option<Project>, Vec<(usize, u32, u32)>, Vec<String>) {
    let mut left = Vec::new();
    let Ok(before) = project::read_project_data(original) else { return (None, None, Vec::new(), left) };
    let known: HashSet<u32> = before.tracks.iter().map(|t| t.channel).filter(|c| *c != 0).collect();
    let new: Vec<usize> = (0..p.tracks.len()).filter(|&i| p.tracks[i].channel == 0 || !known.contains(&p.tracks[i].channel)).collect();
    let mut data = original.to_vec();
    // (deleted tracks first: deltrack.rs)
    let now: HashSet<u32> = p.tracks.iter().map(|t| t.channel).collect();
    let mut gone_strips = Vec::new();
    for (bi, b) in before.tracks.iter().enumerate().filter(|(_, b)| b.channel != 0 && !now.contains(&b.channel)) {
        match crate::deltrack::delete_track(&data, b.channel) {
            Ok(d) => {
                data = d;
                gone_strips.extend(before.mixer.track_strip.get(bi).copied().flatten());
            }
            Err(e) => left.push(format!("deleted track “{}” ({e})", b.name)),
        }
    }
    let mut q = p.clone();
    // (a deleted track's strip is no longer shown: out of the mixer as the file now reads)
    if q.mixer.strips.len() == before.mixer.strips.len() {
        gone_strips.sort_unstable();
        for &s in gone_strips.iter().rev() {
            let m = &mut q.mixer;
            m.strips.remove(s);
            m.sends.retain(|x| x.from != s);
            for x in m.sends.iter_mut().filter(|x| x.from > s) {
                x.from -= 1;
            }
            if m.track_strip.len() > q.tracks.len() {
                if let Some(k) = m.track_strip.iter().position(|x| *x == Some(s)) {
                    m.track_strip.remove(k);
                    if k < m.track_group.len() {
                        m.track_group.remove(k);
                    }
                }
            }
            for x in m.track_strip.iter_mut().flatten() {
                if *x > s {
                    *x -= 1;
                }
            }
        }
    }
    let mut channels = Vec::new();
    for &i in &new {
        let t = &p.tracks[i];
        // (a new Drummer track: Logic's Session Player track isn't written yet, so it goes in as a
        // software instrument track with the drummer's notes as MIDI regions: nothing is lost,
        // Logic plays it, and Studio's sidecar brings the drummer back on opening; issue 4)
        let kind = if t.kind == project::TrackKind::Drummer { project::TrackKind::Instrument } else { t.kind };
        if t.kind == project::TrackKind::Drummer {
            q.tracks[i].kind = project::TrackKind::Instrument;
        }
        let was: HashSet<u32> = project::read_project_data(&data).map(|x| x.tracks.iter().map(|t| t.channel).collect()).unwrap_or_default();
        match crate::newtrack::add_track(&data, kind, &t.name) {
            Ok(d) => {
                let Some(c) = project::read_project_data(&d).ok().and_then(|x| x.tracks.iter().map(|t| t.channel).find(|c| !was.contains(c))) else { continue };
                data = d;
                q.tracks[i].channel = c;
                channels.push((i, c, 0));
            }
            Err(e) => left.push(format!("new track “{}” ({e})", t.name)),
        }
    }
    // the order: the file's tracks in the project's order (tracks the file doesn't have left out)
    if let Ok(now) = project::read_project_data(&data) {
        let file: Vec<u32> = now.tracks.iter().map(|t| t.channel).collect();
        let want: Vec<u32> = q.tracks.iter().map(|t| t.channel).filter(|c| file.contains(c)).collect();
        let mut order: Vec<usize> = want.iter().filter_map(|c| file.iter().position(|f| f == c)).collect();
        let mut seen = HashSet::new();
        order.retain(|x| seen.insert(*x));
        order.extend((0..file.len()).filter(|x| !seen.contains(x)));
        if order.iter().enumerate().any(|(k, &x)| k != x) {
            match crate::newtrack::reorder_tracks(&data, &order) {
                Ok(d) => data = d,
                Err(e) => left.push(format!("track order ({e})")),
            }
        }
    }
    // (new sends to buses: Logic makes the aux, newaux.rs)
    crate::newaux::new_sends(&before, &mut data, &mut q, &mut left);
    if channels.is_empty() && data == original {
        return (None, None, channels, left);
    }
    if let Ok(now) = project::read_project_data(&data) {
        for t in q.tracks.iter_mut() {
            if let Some(f) = now.tracks.iter().find(|f| f.channel == t.channel && t.channel != 0) {
                t.row = f.row;
                // (plug-ins as read: the new file's when unchanged from what was read, or new)
                let was = before.tracks.iter().find(|b| b.channel == t.channel).map(|b| &b.plugins);
                if was.is_none_or(|w| *w == t.plugins) {
                    t.plugins = f.plugins.clone();
                }
            }
        }
    }
    for c in channels.iter_mut() {
        c.2 = q.tracks[c.0].row;
    }
    (Some(data), Some(q), channels, left)
}

fn save_into(p: &Project, original: &[u8]) -> Result<Saved, chunks::Error> {
    let chunks = chunks::walk(original)?;
    let mut before = project::read_project_data(original).map_err(|_| chunks::Error::NotProjectData)?;
    // (as the app opened it: audio regions' lengths from their files where the project has none)
    if p.audio_dir.is_some() {
        before.audio_dir = p.audio_dir.clone();
        project::attach_audio(&mut before);
    }
    let mut unsaved = Vec::new();
    // regions now, by where they came from
    let mut now: HashMap<Source, &project::Region> = HashMap::new();
    // regions made here from a read one (copies, pastes): written as new sequences
    // (with the track it goes on: channel object, row; new MIDI regions with only their notes)
    let mut new_regions: Vec<(&project::Region, Source, (u32, u32), bool)> = Vec::new();
    let mut new_audio: Vec<(&project::Region, (u32, u32))> = Vec::new();
    // (take folders read from the file: their lanes and comp stay as Logic wrote them; a comp
    // or take chosen here isn't written yet)
    let take_ids: HashSet<u32> = before.takes.iter().flat_map(|f| f.takes.iter().chain(f.more.iter().map(|m| &m.1))).filter_map(|r| r.source.map(|s| s.folder)).collect();
    let file_folder = |ti: usize, r: &project::Region| {
        p.takes.iter().any(|f| f.track == ti && f.takes.iter().any(|t| t.source.is_some_and(|s| take_ids.contains(&s.folder))) && f.overlaps(r.start, r.start + r.length) && r.audio.as_ref().is_some_and(|a| f.takes.iter().chain(f.more.iter().map(|m| &m.1)).any(|t| t.audio.as_ref().is_some_and(|x| x.file == a.file))))
    };
    let mut take_edit = false;
    for (ti, t) in p.tracks.iter().enumerate() {
        let at = (t.channel, t.row);
        for r in &t.regions {
            if r.source.is_none() && file_folder(ti, r) {
                take_edit = true;
                continue;
            }
            match (r.source, r.origin) {
                (Some(s), _) if !now.contains_key(&s) => {
                    now.insert(s, r);
                }
                _ if t.channel == 0 => unsaved.push(r.name.clone()),
                (_, Some(o)) if o.seq.is_some() && r.audio.is_none() => new_regions.push((r, o, at, false)),
                _ if r.audio.is_some() => new_audio.push((r, at)),
                _ => match midi_model(&before, t.channel) {
                    Some(o) => new_regions.push((r, o, at, true)),
                    None => unsaved.push(r.name.clone()),
                },
            }
        }
    }
    let was: Vec<Source> = before.tracks.iter().flat_map(|t| t.regions.iter()).filter_map(|r| r.source).collect();
    // per folder: moves and removals; per sequence: notes
    let mut moved: BTreeMap<u32, HashMap<(u32, Option<u32>, u32), u32>> = BTreeMap::new();
    let mut removed: BTreeMap<u32, HashSet<(u32, Option<u32>, u32)>> = BTreeMap::new();
    let mut notes: HashMap<u32, (u32, Vec<events::Note>)> = HashMap::new();
    let mut props: BTreeMap<u32, HashMap<(u32, Option<u32>, u32), project::RegionProps>> = BTreeMap::new();
    let before_regions: HashMap<Source, &project::Region> = before.tracks.iter().flat_map(|t| t.regions.iter()).filter_map(|r| Some((r.source?, r))).collect();
    for s in &was {
        let key = (s.pos, s.seq, s.audio_region);
        match now.get(s) {
            None if take_ids.contains(&s.folder) => take_edit = true,
            None => {
                removed.entry(s.folder).or_default().insert(key);
            }
            Some(r) => {
                // (by how far it moved: a placed folder's regions count from the folder's start)
                let was_at = before_regions.get(s).map_or(s.pos.saturating_sub(BAR_ONE), |b| b.start);
                if r.start != was_at {
                    moved.entry(s.folder).or_default().insert(key, (s.pos as i64 + r.start as i64 - was_at as i64).max(0) as u32);
                }
                if before_regions.get(s).is_some_and(|b| kept_props(&b.props) != kept_props(&r.props)) {
                    props.entry(s.folder).or_default().insert(key, r.props);
                }
                if let Some(seq) = s.seq {
                    if r.audio.is_none() {
                        notes.insert(seq, (r.start, r.notes.clone()));
                    }
                }
            }
        }
    }
    // the last EvSq of each id is the live one (as the reader takes it)
    let mut last: HashMap<u32, usize> = HashMap::new();
    for (i, c) in chunks.iter().enumerate() {
        if c.is("EvSq") {
            last.insert(c.id, i);
        }
    }
    // new sequences: ids after the highest in use; each a copy of its model's MSeq / Trak / EvSq
    // chunks (the last of each id), inserted after the model's EvSq; a placement record (a copy
    // of the model's) added to the folder
    // (Logic's N45: the lowest id not in use, 0x40000 apart)
    let used: HashSet<u32> = chunks.iter().filter(|c| c.is("MSeq") || c.is("Trak") || c.is("EvSq")).map(|c| c.id & 0xFFFF_0000).collect();
    let free_from = |from: u32| (from..).step_by(0x4_0000).find(|i| !used.contains(i)).unwrap_or(from);
    let mut next_id = free_from(0x4_0000);
    let mut after_evsq: HashMap<usize, Vec<Vec<u8>>> = HashMap::new();
    let mut added_placements: HashMap<u32, Vec<(u32, Vec<u8>)>> = HashMap::new();
    for (r, o, (channel, row), fresh) in &new_regions {
        let seq = o.seq.unwrap_or(0);
        let find = |tag: &str| chunks.iter().enumerate().filter(|(_, c)| c.is(tag) && c.id == seq).last();
        let (Some((_, m)), Some((_, t)), Some((ei, e))) = (find("MSeq").filter(|x| x.1.layout_known()), find("Trak").filter(|x| x.1.layout_known()), find("EvSq")) else {
            unsaved.push(r.name.clone());
            continue;
        };
        let Some(folder_ev) = chunks.iter().filter(|c| c.is("EvSq") && c.id == o.folder).last() else {
            unsaved.push(r.name.clone());
            continue;
        };
        let Some(model_pl) = events::records(folder_ev.payload).into_iter().find(|x| events::placement(x).is_some_and(|pl| pl.pos == o.pos && pl.sequence.map(|s| s << 16) == o.seq)) else {
            unsaved.push(r.name.clone());
            continue;
        };
        let id = next_id;
        next_id = free_from(next_id + 0x4_0000);
        let with_id = |raw: &[u8], payload: Option<Vec<u8>>| {
            let mut h = raw[..36].to_vec();
            h[8..12].copy_from_slice(&id.to_le_bytes());
            let pl = payload.unwrap_or_else(|| raw[36..].to_vec());
            h[28..36].copy_from_slice(&(pl.len() as u64).to_le_bytes());
            h.extend(pl);
            h
        };
        let list = after_evsq.entry(ei).or_default();
        let named = crate::morewrites::set_mseq_name(m.payload, &r.name).filter(|_| !r.name.is_empty());
        let mut named = named.unwrap_or_else(|| m.payload.to_vec());
        crate::morewrites::set_region_span(&mut named, r.start, r.length);
        // (N46: a split's or copy's MSeq has its own number @0xF0; N45: a new empty region 0
        // there, and without the model's bytes @0xBF and @0x104)
        let at = |off: usize| crate::morewrites::mseq_at(&named, off);
        if let (Some(f0), Some(bf), Some(x104)) = (at(0xF0), at(0xBF), at(0x104)) {
            named[f0..f0 + 2].copy_from_slice(&((id >> 16) as u16).to_le_bytes());
            if *fresh {
                named[f0] = 0;
                named[bf] = 0;
                named[x104] = 0;
            }
        }
        list.push(with_id(m.raw, Some(named)));
        list.push(with_id(t.raw, None));
        // (a new region: the model's notes and controllers left behind)
        let events_from = if *fresh { only_end(e.payload) } else { e.payload.to_vec() };
        list.push(with_id(e.raw, Some(rebuild_notes(&events_from, &in_region(&r.notes, r.start)))));
        let mut pl = model_pl.bytes.clone();
        let pos = (r.start + BAR_ONE).to_le_bytes();
        pl[4..7].copy_from_slice(&pos[..3]);
        pl[7] = pos[3] & 0x7F;
        pl[32..36].copy_from_slice(&(id >> 16).to_le_bytes());
        // on the track it's on now (a copy may have been pasted on another)
        pl[16..20].copy_from_slice(&channel.to_le_bytes());
        pl[20..22].copy_from_slice(&(*row as u16).to_le_bytes());
        set_props(&mut pl, &r.props);
        added_placements.entry(o.folder).or_default().push((r.start + BAR_ONE, pl));
    }
    let mut file_uses: HashMap<usize, u32> = HashMap::new();
    new_audio_regions(p, &chunks, &before, &new_audio, &mut after_evsq, &mut added_placements, &mut file_uses, &mut unsaved);
    // track automation: each channel's sequence rewritten when its lanes changed
    let mut unsaved_automation = Vec::new();
    let auto_seqs = automation_sequences(&chunks);
    let mut auto_lanes: HashMap<u32, Vec<project::AutoLane>> = HashMap::new();
    for t in &p.tracks {
        let was = before.tracks.iter().find(|b| b.channel == t.channel && t.channel != 0).map_or(&[][..], |b| b.automation.as_slice());
        if t.automation.iter().any(|l| l.plugin.is_none() && l.curves.iter().any(|c| c.1 < 0)) {
            unsaved_automation.push(format!("automation curves bent the other way on {}", t.name));
        }
        if !crate::automation::changed(was, &t.automation) {
            continue;
        }
        match auto_seqs.get(&t.channel).filter(|_| t.channel != 0) {
            Some(&seq) => {
                auto_lanes.entry(seq).or_insert_with(|| t.automation.clone());
            }
            None => unsaved_automation.push(format!("automation on {}", t.name)),
        }
    }
    let unchanged = |c: &Chunk| c.raw.to_vec();
    let mut body: Vec<u8> = Vec::with_capacity(original.len());
    for (i, c) in chunks.iter().enumerate() {
        let live = c.is("EvSq") && last.get(&c.id) == Some(&i);
        let new_payload = if live && auto_lanes.contains_key(&c.id) {
            Some(crate::automation::write_lanes(c.payload, &auto_lanes[&c.id]))
        } else if live && notes.contains_key(&c.id) {
            let old_notes: Vec<events::Note> = events::records(c.payload).iter().filter_map(events::note).collect();
            let (start, want) = &notes[&c.id];
            // (compared as the reader reads them: notes Logic put before the region's start read
            // at its start, and stay as they are)
            let same = old_notes.len() == want.len() && old_notes.iter().zip(want).all(|(a, b)| a.pitch == b.pitch && a.velocity == b.velocity && a.len == b.len && (a.pos + start).saturating_sub(events::REGION_ONE) == b.pos);
            (!same).then(|| rebuild_notes(c.payload, &in_region(want, *start)))
        } else if live && (moved.contains_key(&c.id) || removed.contains_key(&c.id) || added_placements.contains_key(&c.id) || props.contains_key(&c.id)) {
            let mut pl = rebuild_placements(c.payload, moved.get(&c.id).unwrap_or(&HashMap::new()), removed.get(&c.id).unwrap_or(&HashSet::new()), props.get(&c.id).unwrap_or(&HashMap::new()));
            if let Some(add) = added_placements.get(&c.id) {
                // the new placements in among the others, in time order, before the end marker
                let end = pl.split_off(pl.len().saturating_sub(16));
                let mut recs: Vec<(u32, Vec<u8>)> = events::records(&pl).into_iter().map(|r| (r.pos, r.bytes)).collect();
                recs.extend(add.iter().cloned());
                recs.sort_by_key(|x| x.0);
                pl = recs.into_iter().flat_map(|x| x.1).collect();
                pl.extend(end);
            }
            Some(pl)
        } else {
            None
        };
        match new_payload {
            None => match file_uses.get(&i).and_then(|&n| aufl_with_more_regions(c.raw, n)) {
                Some(raw) => body.extend(raw),
                None => body.extend(unchanged(c)),
            },
            Some(pl) => {
                let mut h = c.raw[..36].to_vec();
                h[28..36].copy_from_slice(&(pl.len() as u64).to_le_bytes());
                body.extend(h);
                body.extend(pl);
            }
        }
        if let Some(extra) = after_evsq.get(&i) {
            for x in extra {
                body.extend(x);
            }
        }
    }
    // the tempo: the Song chunk's three copies and the tempo list's first event (BPM × 10000),
    // when it changed (a single tempo; tempo changes aren't written yet)
    let tempo_now = (p.tempo * 10000.0).round() as u32;
    let tempo_was = (before.tempo * 10000.0).round() as u32;
    let mut data = original[..24].to_vec();
    data[0x10..0x14].copy_from_slice(&(body.len() as u32).to_le_bytes());
    data.extend(body);
    if tempo_now != tempo_was && tempo_now > 0 {
        set_tempo(&mut data, tempo_was, tempo_now);
    }
    // the Project End marker (Song +0x1A4)
    if let Some(end) = p.end.filter(|e| Some(*e) != before.end) {
        crate::projend::write(&mut data, end);
    }
    let (data, mut left_out) = crate::writeback::apply(p, &before, data);
    if take_edit {
        left_out.push("a take folder's takes or comp chosen here (the file keeps Logic's)".into());
    }
    Ok(Saved { data, unsaved, unsaved_automation, left_out, channels: Vec::new() })
}

/// The alternative's MetaData.plist summary follows the song (Logic and Finder read it): tempo,
/// signature, key (format-analysis §18) and the audio files the regions use.
pub fn update_metadata(alt: &std::path::Path, p: &Project) {
    let path = alt.join("MetaData.plist");
    let Ok(plist::Value::Dictionary(mut d)) = plist::Value::from_file(&path) else { return };
    let before = d.clone();
    let num = |v: &plist::Value| v.as_real().or_else(|| v.as_signed_integer().map(|i| i as f64));
    if d.get("BeatsPerMinute").and_then(num).is_some_and(|w| (w - p.tempo).abs() > 1e-6) {
        d.insert("BeatsPerMinute".into(), plist::Value::Real(p.tempo));
    }
    let int = |d: &plist::Dictionary, k: &str| d.get(k).and_then(|v| v.as_signed_integer());
    if int(&d, "SongSignatureNumerator").is_some_and(|n| n != p.signature.0 as i64) {
        d.insert("SongSignatureNumerator".into(), plist::Value::Integer((p.signature.0 as i64).into()));
    }
    if int(&d, "SongSignatureDenominator").is_some_and(|n| n != p.signature.1 as i64) {
        d.insert("SongSignatureDenominator".into(), plist::Value::Integer((p.signature.1 as i64).into()));
    }
    if let Some(k) = events::key_byte(&p.key) {
        let s = events::key_string(k);
        let mut parts = s.split(' ');
        let (root, gender) = (parts.next().unwrap_or("C").replace('\u{266d}', "b").replace('\u{266f}', "#"), parts.next().unwrap_or("major").to_string());
        if d.contains_key("SignatureKey") && int(&d, "SignatureKey") != Some(k as i64) {
            d.insert("SignatureKey".into(), plist::Value::Integer((k as i64).into()));
        }
        if d.get("SongKey").and_then(|v| v.as_string()).is_some_and(|v| v != root) {
            d.insert("SongKey".into(), plist::Value::String(root));
        }
        if d.get("SongGenderKey").and_then(|v| v.as_string()).is_some_and(|v| v != gender) {
            d.insert("SongGenderKey".into(), plist::Value::String(gender));
        }
    }
    // (package-relative: "Audio Files/<name>")
    if let Some(plist::Value::Array(list)) = d.get_mut("AudioFiles") {
        let have: Vec<String> = list.iter().filter_map(|v| v.as_string().map(str::to_string)).collect();
        let mut add: Vec<String> = Vec::new();
        for r in p.tracks.iter().flat_map(|t| t.regions.iter()) {
            if let Some(n) = r.audio.as_ref().and_then(|a| a.file.file_name()).map(|n| format!("Audio Files/{}", n.to_string_lossy())) {
                if !have.contains(&n) && !add.contains(&n) {
                    add.push(n);
                }
            }
        }
        list.extend(add.into_iter().map(plist::Value::String));
    }
    if d != before {
        let mut buf = Vec::new();
        if plist::Value::Dictionary(d).to_writer_binary(&mut buf).is_ok() {
            let _ = write_atomic(&path, &buf);
        }
    }
}

/// Writes `data` to `path` via a sibling temp file, `sync_all`, and atomic rename so a crash or
/// disk-full error never truncates an existing file.
pub fn write_atomic(path: &std::path::Path, data: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    use std::sync::atomic::{AtomicU64, Ordering};

    static SEQ: AtomicU64 = AtomicU64::new(0);
    let parent = path.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or_else(|| std::path::Path::new("."));
    let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("file");
    let pid = std::process::id();
    let mut tmp = None;
    let mut file = None;
    for _ in 0..64 {
        let seq = SEQ.fetch_add(1, Ordering::Relaxed);
        let candidate = parent.join(format!(".{name}.{pid}.{seq}.tmp"));
        match std::fs::OpenOptions::new().write(true).create_new(true).open(&candidate) {
            Ok(f) => {
                tmp = Some(candidate);
                file = Some(f);
                break;
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        }
    }
    let (Some(tmp), Some(mut file)) = (tmp, file) else {
        return Err(std::io::Error::new(std::io::ErrorKind::AlreadyExists, "could not allocate temp file"));
    };
    let res = file.write_all(data).and_then(|()| file.sync_all());
    drop(file);
    if let Err(e) = res {
        let _ = std::fs::remove_file(&tmp);
        return Err(e);
    }
    if let Err(e) = std::fs::rename(&tmp, path) {
        let _ = std::fs::remove_file(&tmp);
        return Err(e);
    }
    Ok(())
}

/// Writes a new tempo (BPM × 10000) where the old one sits: the Song chunk's three fields (0x92,
/// 0xEA, 0x3A6 from its start) and the tempo list's events (second EvSq id 0, kind 0x60).
fn set_tempo(data: &mut [u8], was: u32, now: u32) {
    let Ok(chunks) = chunks::walk(data) else { return };
    let mut spots = Vec::new();
    let mut flag = None;
    // (an older project's version 3 Song holds the tempo at the same places)
    if let Some(song) = chunks.iter().find(|c| c.is("Song") && (c.layout_known() || c.version == 3)) {
        for off in [0x92usize, 0xEA, 0x3A6] {
            if song.u32_at(off) == Some(was) {
                spots.push(song.start + off);
            }
        }
        // (N40: Logic sets the byte @0xFC once the tempo was changed)
        if song.raw.len() > 0xFC && song.layout_known() {
            flag = Some(song.start + 0xFC);
        }
    }
    if let Some(list) = chunks.iter().filter(|c| c.is("EvSq") && c.id == 0).nth(1) {
        let base = list.start + 36;
        let mut i = 0;
        while i + 32 <= list.payload.len() {
            let u = &list.payload[i..];
            if u[0] == 0x60 && u32::from_le_bytes([u[16], u[17], u[18], u[19]]) == was {
                spots.push(base + i + 16);
            }
            i += 16;
        }
    }
    for at in spots {
        data[at..at + 4].copy_from_slice(&now.to_le_bytes());
    }
    if let Some(at) = flag {
        data[at] = 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn note(pitch: u8, pos: u32) -> events::Note {
        events::Note { channel: 0, pitch, velocity: 90, pos, len: 240, muted: false }
    }

    #[test]
    fn note_records_carry_the_values() {
        let b = note_record(None, &note(64, 960));
        let r = events::records(&b);
        assert_eq!(r.len(), 1, "one record of two units");
        assert_eq!(events::note(&r[0]), Some(events::Note { channel: 0, pitch: 64, velocity: 90, pos: 960, len: 240, muted: false }));
    }

    #[test]
    fn rebuilt_notes_are_in_time_order_with_the_end_marker_last() {
        let mut payload = note_record(None, &note(60, 0));
        let mut end = vec![0u8; 16];
        end[0] = 0xF1;
        end[4..8].copy_from_slice(&events::END.to_le_bytes());
        payload.extend(&end);
        let out = rebuild_notes(&payload, &[note(67, 1920), note(62, 480)]);
        let notes: Vec<_> = events::records(&out).iter().filter_map(events::note).map(|n| (n.pitch, n.pos)).collect();
        assert_eq!(notes, vec![(62, 480), (67, 1920)]);
        assert_eq!(&out[out.len() - 16..], &end[..]);
    }

    /// The research's sample projects, when this checkout has them (testdata-private, or the
    /// main checkout's).
    fn sample(name: &str) -> Option<Vec<u8>> {
        let here = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../testdata-private/sample-files");
        let main = std::path::PathBuf::from(std::env::var("HOME").ok()?).join("research-private/logic-linux/testdata-private/sample-files");
        [here, main].iter().map(|d| d.join(name).join("Alternatives/000/ProjectData")).find(|p| p.exists()).and_then(|p| std::fs::read(p).ok())
    }

    /// N32: R01's audio region repeated once (copied right after itself). Logic adds an AuRg
    /// (own UUID, region number 1) and counts the file's regions up in its AuFl.
    #[test]
    fn audio_region_copy_matches_n32() {
        let (Some(orig), Some(want)) = (sample("R01-render-Compressor-Opto.logicx"), sample("N32-audio-region-repeated-once.logicx")) else { return };
        let mut p = project::read_project_data(&orig).unwrap();
        let t = p.tracks.iter().position(|t| t.regions.iter().any(|r| r.audio.is_some())).unwrap();
        let mut c = p.tracks[t].regions.iter().find(|r| r.audio.is_some()).unwrap().clone();
        c.origin = c.source.take();
        c.start += c.length;
        c.name = format!("{}.1", c.name); // (Logic's name for the copy)
        p.tracks[t].regions.push(c);
        let s = save(&p, &orig).unwrap();
        let pick = |d: &[u8], tag: &str| -> Vec<(u32, u32, Vec<u8>)> { chunks::walk(d).unwrap().iter().filter(|c| c.is(tag) && !c.is("USEl")).map(|c| (c.id, c.u32_at(12).unwrap_or(0), c.payload.to_vec())).collect() };
        assert_eq!(pick(&s.data, "AuFl"), pick(&want, "AuFl"), "AuFl as Logic's");
        let (got, exp) = (pick(&s.data, "AuRg"), pick(&want, "AuRg"));
        assert_eq!(got.len(), exp.len());
        let mask = |pl: &[u8]| { let mut v = pl.to_vec(); if let Some(u) = crate::writeback::aurg_uuid_at(&v) { v[u..u + 16].fill(0) } v[0x2A..0x32].fill(0); v };
        for (g, e) in got.iter().zip(&exp) {
            assert_eq!((g.0, g.1), (e.0, e.1));
            assert_eq!(mask(&g.2), mask(&e.2), "AuRg {:x}", g.1);
        }
    }

    /// N26: E08 with a Channel EQ parameter automated. The plug-in lane is read from Logic's
    /// file and written into E08 as Logic wrote it (0x50 + slot records, float values).
    #[test]
    fn plugin_automation_matches_n26() {
        let (Some(orig), Some(want)) = (sample("E08-volume-automation.logicx"), sample("N26-plugin-automation-eq.logicx")) else { return };
        let n = project::read_project_data(&want).unwrap();
        let t = n.tracks.iter().position(|t| t.automation.iter().any(|l| l.plugin.is_some())).expect("N26 has a plug-in lane");
        let lane = n.tracks[t].automation.iter().find(|l| l.plugin.is_some()).unwrap().clone();
        assert_eq!(lane.plugin, Some((2, 0x16)), "{lane:?}");
        let mut p = project::read_project_data(&orig).unwrap();
        p.tracks[t].automation.push(lane.clone());
        let s = save(&p, &orig).unwrap();
        assert!(s.unsaved_automation.is_empty(), "{:?}", s.unsaved_automation);
        let plug = |d: &[u8]| -> Vec<Vec<u8>> { chunks::walk(d).unwrap().iter().filter(|c| c.is("EvSq")).flat_map(|c| events::records(c.payload)).filter(|r| events::plugin_automation(r).is_some()).map(|r| { let mut b = r.bytes.clone(); b[15] &= 0x7F; b }).collect() };
        let (got, exp) = (plug(&s.data), plug(&want));
        assert_eq!(got.len(), 2, "{got:x?}");
        assert_eq!(got, exp);
        let back = project::read_project_data(&s.data).unwrap();
        assert!(back.tracks[t].automation.contains(&lane));
    }

    /// Every live AuCU by (channel, slot): its payload (the last copy, undo chunks left out).
    fn units(d: &[u8]) -> std::collections::BTreeMap<(u32, u32), Vec<u8>> {
        chunks::walk(d).unwrap().iter().filter(|c| c.is("AuCU")).map(|c| ((c.u32_at(12).unwrap() >> 16, c.u32_at(16).unwrap() >> 16), c.payload.to_vec())).collect()
    }

    /// The strip AuCO of object `ch` (chunk bytes).
    fn strip_raw(d: &[u8], ch: u32) -> Vec<u8> {
        chunks::walk(d).unwrap().iter().filter(|c| c.is("AuCO") && c.raw.len() > 0xC0 && c.u32_at(12).unwrap() >> 16 == ch).map(|c| c.raw.to_vec()).last().unwrap()
    }

    fn eq_track(p: &mut Project) -> &mut Vec<crate::plugin::Plugin> {
        let t = p.tracks.iter().position(|t| t.plugins.iter().any(|u| u.name == "Channel EQ")).expect("E04's EQ");
        &mut p.tracks[t].plugins
    }

    /// N10: E04's Channel EQ bypassed: the unit's payload byte 0x70 only.
    #[test]
    fn plugin_bypass_matches_n10() {
        let (Some(orig), Some(want)) = (sample("E04-channel-eq-default.logicx"), sample("N10-channel-eq-bypassed.logicx")) else { return };
        let n = project::read_project_data(&want).unwrap();
        assert!(n.plugins.iter().any(|u| u.name == "Channel EQ" && u.bypass));
        let mut p = project::read_project_data(&orig).unwrap();
        assert!(!p.plugins.iter().any(|u| u.bypass));
        eq_track(&mut p).iter_mut().find(|u| u.name == "Channel EQ").unwrap().bypass = true;
        let s = save(&p, &orig).unwrap();
        assert_eq!(units(&s.data)[&(7, 3)], units(&want)[&(7, 3)]);
        assert!(project::read_project_data(&s.data).unwrap().plugins.iter().any(|u| u.name == "Channel EQ" && u.bypass));
    }

    /// N08: E04's Channel EQ removed: its unit gone, the strip's slot flag @0xB4 cleared.
    #[test]
    fn plugin_remove_matches_n08() {
        let (Some(orig), Some(want)) = (sample("E04-channel-eq-default.logicx"), sample("N08-plugin-removed-channel-eq.logicx")) else { return };
        let mut p = project::read_project_data(&orig).unwrap();
        eq_track(&mut p).retain(|u| u.name != "Channel EQ");
        let s = save(&p, &orig).unwrap();
        let (g, w) = (units(&s.data), units(&want));
        assert!(!g.contains_key(&(7, 3)) && !w.contains_key(&(7, 3)));
        assert_eq!(strip_raw(&s.data, 7)[0x40..], strip_raw(&want, 7)[0x40..]);
        assert!(!project::read_project_data(&s.data).unwrap().plugins.iter().any(|u| u.name == "Channel EQ"));
    }

    /// N07b: a default Compressor added to Audio FX slot 2 (unit 4) on N07a (E04 re-saved by
    /// Logic 13): a new AuCU, the strip's later units +1, its slot table grown, and the
    /// project-wide plug-in count in every AuCO (@0x42) and the AuCn (@0x61) raised.
    #[test]
    fn plugin_add_matches_n07b() {
        let (Some(orig), Some(want)) = (sample("N07a-E04-noop-resave.logicx"), sample("N07b-compressor-added-slot2-small-diff.logicx")) else { return };
        let mut p = project::read_project_data(&orig).unwrap();
        let mut c = crate::plugin::read_unit(crate::plugin::default_unit("Compressor").unwrap()).unwrap();
        c.slot = 4;
        eq_track(&mut p).push(c);
        let s = save(&p, &orig).unwrap();
        assert!(s.left_out.is_empty(), "{:?}", s.left_out);
        let pick = |d: &[u8], tag: &str| -> Vec<Vec<u8>> { chunks::walk(d).unwrap().iter().filter(|c| c.is(tag)).map(|c| c.raw.to_vec()).collect() };
        let (g, w) = (pick(&s.data, "AuCO"), pick(&want, "AuCO"));
        assert_eq!(g.len(), w.len());
        for (k, (a, b)) in g.iter().zip(&w).enumerate() {
            let d: Vec<(usize, u8, u8)> = (0..a.len().max(b.len())).filter(|&j| a.get(j) != b.get(j)).map(|j| (j, a.get(j).copied().unwrap_or(0), b.get(j).copied().unwrap_or(0))).take(12).collect();
            assert!(d.is_empty(), "AuCO {k} len {} vs {}: {d:x?}", a.len(), b.len());
        }
        assert_eq!(pick(&s.data, "AuCn"), pick(&want, "AuCn"));
        let mask = |v: Vec<Vec<u8>>| -> Vec<Vec<u8>> { v.into_iter().map(|mut r| { if r.len() == 36 + 340 { r[36 + 320..36 + 336].fill(0) } r }).collect() };
        // (every unit's header, i.e. the renumbering, and the new unit but its UUID; Logic also
        // re-mints UUIDs inside some archived units on save, left as they were)
        let (g, w) = (mask(pick(&s.data, "AuCU")), mask(pick(&want, "AuCU")));
        assert_eq!(g.iter().map(|r| r[..36].to_vec()).collect::<Vec<_>>(), w.iter().map(|r| r[..36].to_vec()).collect::<Vec<_>>());
        assert_eq!(g.iter().filter(|r| r.len() == 376).collect::<Vec<_>>(), w.iter().filter(|r| r.len() == 376).collect::<Vec<_>>());
        assert!(project::read_project_data(&s.data).unwrap().plugins.iter().any(|u| u.name == "Compressor" && u.slot == 4));
    }

    /// N09: E04's Channel EQ replaced by a default Compressor in the same slot.
    #[test]
    fn plugin_replace_matches_n09() {
        let (Some(orig), Some(want)) = (sample("E04-channel-eq-default.logicx"), sample("N09-plugin-replaced-eq-by-compressor.logicx")) else { return };
        let mut p = project::read_project_data(&orig).unwrap();
        eq_track(&mut p).iter_mut().find(|u| u.name == "Channel EQ").unwrap().name = "Compressor".into();
        let s = save(&p, &orig).unwrap();
        assert_eq!(units(&s.data)[&(7, 3)], units(&want)[&(7, 3)]);
        assert!(project::read_project_data(&s.data).unwrap().plugins.iter().any(|u| u.name == "Compressor" && u.slot == 3));
    }

    /// N11 / N12: E07's Bus 1 send at -12 dB, then Pre fader.
    #[test]
    fn send_level_and_pre_match_n11_n12() {
        let (Some(orig), Some(n11), Some(n12)) = (sample("E07-send-bus1.logicx"), sample("N11-send-level-minus12.logicx"), sample("N12-send-pre-fader.logicx")) else { return };
        let a = project::read_project_data(&n11).unwrap();
        assert!((a.mixer.sends[0].level_db + 12.0).abs() < 0.3, "{:?}", a.mixer.sends);
        assert!(!a.mixer.sends[0].pre);
        assert!(project::read_project_data(&n12).unwrap().mixer.sends[0].pre);
        let send = |d: &[u8]| units(d).into_iter().find(|(k, v)| k.0 == 7 && v.len() == 76).unwrap().1;
        let mut p = project::read_project_data(&orig).unwrap();
        p.mixer.sends[0].pre = true;
        assert_eq!(send(&save(&p, &orig).unwrap().data), send(&n12));
        let mut p = project::read_project_data(&orig).unwrap();
        p.mixer.sends[0].level_db = -12.0;
        let s = save(&p, &orig).unwrap();
        let (g, w) = (send(&s.data), send(&n11));
        // the flags as Logic's; the position from Studio's fader law (45.1 for Logic's 44.85:
        // Logic's own law isn't decoded, E23 + N11 don't fit one curve)
        assert_eq!((g[0x10], g[0x12]), (w[0x10], w[0x12]));
        assert!(g[0x11].abs_diff(w[0x11]) <= 1 && g[0x1B] == g[0x11]);
        assert_eq!(g[..0x11], w[..0x11]);
        assert_eq!(g[0x12..0x18], w[0x12..0x18]);
        assert_eq!(g[0x1C..], w[0x1C..]);
        let back = project::read_project_data(&s.data).unwrap();
        assert!((back.mixer.sends[0].level_db + 12.0).abs() < 0.1);
    }

    /// The volume lane's records (16-byte units) of the one automation sequence.
    fn vol_units(d: &[u8]) -> Vec<[u8; 16]> {
        let c = chunks::walk(d).unwrap();
        let ev = c.iter().filter(|c| c.is("EvSq") && c.payload.first() == Some(&0x50)).last().unwrap();
        ev.payload.chunks_exact(16).map(|u| u.try_into().unwrap()).collect()
    }

    /// N25a: E08's second Volume point lowered (90 -> 51.49): Logic draws the line in with a
    /// point per 1/32 step (flagged 0x40); N25: that segment bent (a curve unit after its first
    /// point, the drawn points bent, same positions).
    #[test]
    fn volume_line_and_curve_match_n25() {
        let (Some(orig), Some(n25a), Some(n25)) = (sample("E08-volume-automation.logicx"), sample("N25a-automation-point-lowered-no-curve.logicx"), sample("N25-automation-curve.logicx")) else { return };
        let lane = |p: &Project| p.tracks.iter().flat_map(|t| t.automation.iter()).find(|l| l.plugin.is_none() && l.param == 7).unwrap().clone();
        let a = lane(&project::read_project_data(&n25a).unwrap());
        assert_eq!(a.points.len(), 2, "drawn-in points aren't the user's");
        assert_eq!(a.points[1].1, 51);
        assert!(a.curves.is_empty());
        let c = lane(&project::read_project_data(&n25).unwrap());
        assert_eq!(c.points, a.points);
        assert_eq!(c.curves, vec![(a.points[0].0, 87)]);
        for (want, curve) in [(&n25a, 0i8), (&n25, 87)] {
            let mut p = project::read_project_data(&orig).unwrap();
            let t = p.tracks.iter().position(|t| !t.automation.is_empty()).unwrap();
            let l = p.tracks[t].automation.iter_mut().find(|l| l.param == 7).unwrap();
            l.points[1].1 = 51;
            if curve != 0 {
                l.curves = vec![(l.points[0].0, curve)];
            }
            let s = save(&p, &orig).unwrap();
            let (g, w) = (vol_units(&s.data), vol_units(want));
            let user = |v: &[[u8; 16]]| -> Vec<[u8; 16]> { v.iter().filter(|u| u[0] == 0x50 && u[15] & 0x40 == 0).map(|u| { let mut u = *u; u[15] &= 0x7F; u[8..11].fill(0); u }).collect() };
            assert_eq!(user(&g), user(&w));
            // the curve unit as Logic's (N25), within Studio's curve step (-99..99 against
            // Logic's finer value: 0x3B08 for 0x3B0C)
            let bend = |v: &[[u8; 16]]| -> Vec<u16> { v.iter().filter(|u| u[7] & 0x80 != 0 && u[0] == 0).map(|u| crate::automation::curve_raw(&[&[0u8; 16][..], &u[..]].concat())).collect() };
            let (bg, bw) = (bend(&g), bend(&w));
            assert_eq!(bg.len(), bw.len());
            assert!(bg.iter().zip(&bw).all(|(a, b)| a.abs_diff(*b) <= 8), "{bg:x?} {bw:x?}");
            let drawn = |v: &[[u8; 16]]| -> Vec<(f64, f64)> { v.iter().filter(|u| u[15] == 0x40).map(|u| (u32::from_le_bytes(u[4..8].try_into().unwrap()) as f64 + u16::from_le_bytes([u[2], u[3]]) as f64 / 65536.0, u32::from_le_bytes(u[8..12].try_into().unwrap()) as f64 / 16_777_216.0)).collect() };
            let (dg, dw) = (drawn(&g), drawn(&w));
            // Studio's end point is 51.0 (a whole step), Logic's 51.49: 1248 drawn points for 1232
            assert_eq!(dg.len(), 39 * 32 - 1);
            assert_eq!(dw.len(), 1232);
            assert!(dg.windows(2).all(|x| x[1].0 > x[0].0 && x[1].1 <= x[0].1));
            if curve == 0 {
                // on Logic's line, within the end point's difference
                for (pos, v) in dg.iter().step_by(97) {
                    let k = dw.partition_point(|x| x.0 < *pos).min(dw.len() - 1);
                    assert!((dw[k].1 - v).abs() < 0.6, "{pos}: {v} vs {:?}", dw[k]);
                }
            }
            let back = lane(&project::read_project_data(&s.data).unwrap());
            assert_eq!(back.points, a.points);
            assert_eq!(back.curves.len(), usize::from(curve != 0));
        }
    }

    /// N26b: N26's Peak 4 Gain lane with two points added (bar 3 +11.7 dB, bar 5 -11.8 dB, E08
    /// is in 3/4). Values: 8.24 on the 0..127 scale, linear in dB for Peak Gain (±24 dB).
    #[test]
    fn plugin_automation_values_match_n26b() {
        let (Some(orig), Some(want)) = (sample("N26-plugin-automation-eq.logicx"), sample("N26b-eq-automation-plus12-minus12.logicx")) else { return };
        let n = project::read_project_data(&want).unwrap();
        let t = n.tracks.iter().position(|t| t.automation.iter().any(|l| l.plugin.is_some())).unwrap();
        let lane = n.tracks[t].automation.iter().find(|l| l.plugin.is_some()).unwrap().clone();
        assert_eq!(lane.plugin, Some((2, 0x16)), "line points (0x40) are not lanes of their own");
        let db = |v: u32| v as f64 / 16_777_216.0 / 127.0 * 48.0 - 24.0;
        let got: Vec<(u32, f64)> = lane.fine.iter().map(|f| (f.0, (db(f.1) * 10.0).round() / 10.0 + 0.0)).collect();
        assert_eq!(got, [(3840, 0.0), (10240, 11.7), (16000, -11.8), (24640, 0.0)]);
        assert_eq!(n.signature.0, 3, "bar 1 = tick 3840, bar 3 = 9600, bar 5 = 15360: Logic's points by eye, a little after");
        let mut p = project::read_project_data(&orig).unwrap();
        *p.tracks[t].automation.iter_mut().find(|l| l.plugin.is_some()).unwrap() = lane.clone();
        let s = save(&p, &orig).unwrap();
        let plug = |d: &[u8]| -> Vec<Vec<u8>> { chunks::walk(d).unwrap().iter().filter(|c| c.is("EvSq")).flat_map(|c| events::records(c.payload)).filter(|r| events::plugin_automation(r).is_some()).map(|r| { let mut b = r.bytes.clone(); b[15] = 0; b }).collect() };
        // (N26b also has a second EvSq holding the lane's four points all at 0 dB, as N26 does not:
        // the track's own list is the first)
        let (g, w) = (plug(&s.data), plug(&want));
        assert_eq!(g[..], w[..4]);
        assert_eq!(events::plugin_value_raw(30.0 / 48.0) >> 24, 79);
    }

    /// N20: N32's two adjacent audio regions, the left one's fade out set to crossfade.
    #[test]
    fn crossfade_matches_n20() {
        let (Some(orig), Some(want)) = (sample("N32-audio-region-repeated-once.logicx"), sample("N20-fade-out-type-crossfade.logicx")) else { return };
        let props = |p: &Project| -> Vec<project::RegionProps> { let mut v: Vec<_> = p.tracks.iter().flat_map(|t| t.regions.iter()).filter(|r| r.audio.is_some()).map(|r| (r.start, r.props)).collect(); v.sort_by_key(|x| x.0); v.into_iter().map(|x| x.1).collect() };
        let n = props(&project::read_project_data(&want).unwrap());
        assert_eq!((n[0].fade_types, n[1].fade_types), ((0, 5), (0x80, 0)));
        let mut p = project::read_project_data(&orig).unwrap();
        let mut rs: Vec<&mut project::Region> = p.tracks.iter_mut().flat_map(|t| t.regions.iter_mut()).filter(|r| r.audio.is_some()).collect();
        rs.sort_by_key(|r| r.start);
        rs[0].props.fade_types.1 = 5;
        rs[1].props.fade_types.0 = 0x80;
        rs[1].props.fade_in = (0, 0);
        let s = save(&p, &orig).unwrap();
        let pick = |d: &[u8]| -> Vec<Vec<u8>> { chunks::walk(d).unwrap().iter().filter(|c| c.is("EvSq")).flat_map(|c| events::records(c.payload)).filter(|r| r.kind == 0x24).map(|r| { let mut b = r.bytes; for u in b.chunks_mut(16) { u[15] &= 0x7F } b }).collect() };
        assert_eq!(pick(&s.data), pick(&want));
        assert_eq!(props(&project::read_project_data(&s.data).unwrap())[0].fade_types, (0, 5));
        let aurg = |d: &[u8]| -> Vec<Vec<u8>> { chunks::walk(d).unwrap().iter().filter(|c| c.is("AuRg")).map(|c| c.raw.to_vec()).collect() };
        assert_eq!(aurg(&s.data), aurg(&want));
    }

    /// N19: R01's audio region at +3 dB Gain: only the placement's byte @52 (and the selection).
    #[test]
    fn region_gain_matches_n19() {
        let (Some(orig), Some(want)) = (sample("R01-render-Compressor-Opto.logicx"), sample("N19-audio-region-gain-plus3.logicx")) else { return };
        let n = project::read_project_data(&want).unwrap();
        let gains: Vec<i8> = n.tracks.iter().flat_map(|t| t.regions.iter()).filter(|r| r.audio.is_some()).map(|r| r.props.gain).collect();
        assert!(gains.contains(&3), "{gains:?}");
        let mut p = project::read_project_data(&orig).unwrap();
        let r = p.tracks.iter_mut().flat_map(|t| t.regions.iter_mut()).find(|r| r.audio.is_some()).unwrap();
        r.props.gain = 3;
        let s = save(&p, &orig).unwrap();
        let pick = |d: &[u8]| -> Vec<Vec<u8>> { chunks::walk(d).unwrap().iter().filter(|c| c.is("EvSq")).flat_map(|c| events::records(c.payload)).filter(|r| r.kind == 0x24).map(|r| { let mut b = r.bytes; for u in b.chunks_mut(16) { u[15] &= 0x7F } b }).collect() };
        let (g, w) = (pick(&s.data), pick(&want));
        assert!(!g.is_empty());
        assert_eq!(g, w);
    }

    #[test]
    fn automation_is_written_back_and_read_again() {
        let Some(orig) = sample("E08-volume-automation.logicx") else { return };
        let p = project::read_project_data(&orig).unwrap();
        assert_eq!(save(&p, &orig).unwrap().data, orig, "unchanged: the same bytes");
        let t = p.tracks.iter().position(|t| !t.automation.is_empty()).expect("E08 has volume automation");
        let mut e = p.clone();
        {
            let lane = &mut e.tracks[t].automation[0];
            lane.points[1].1 = 40;
            lane.points.push((lane.points[1].0 + 1920, 100));
        }
        e.tracks[t].automation.push(project::AutoLane { param: 10, points: vec![(0, 64), (3840, 20)], ..Default::default() });
        let saved = save(&e, &orig).unwrap();
        assert!(saved.unsaved_automation.is_empty(), "{:?}", saved.unsaved_automation);
        let back = project::read_project_data(&saved.data).unwrap();
        let mut want = e.tracks[t].automation.clone();
        let mut got = back.tracks[t].automation.clone();
        want.sort_by_key(|l| l.param);
        got.sort_by_key(|l| l.param);
        assert_eq!(got, want);
        // the rest as it was
        assert_eq!(back.tracks.len(), p.tracks.len());
        assert_eq!(back.tracks[t].regions.len(), p.tracks[t].regions.len());
        // a second track's first automation goes into its own (empty) sequence
        if let Some(u) = (0..e.tracks.len()).find(|&i| i != t && e.tracks[i].channel != 0) {
            let mut e2 = e.clone();
            e2.tracks[u].automation = vec![project::AutoLane { param: 7, points: vec![(0, 90), (7680, 60)], ..Default::default() }];
            let s2 = save(&e2, &orig).unwrap();
            let b2 = project::read_project_data(&s2.data).unwrap();
            if s2.unsaved_automation.is_empty() {
                assert_eq!(b2.tracks[u].automation, e2.tracks[u].automation);
            }
        }
    }
}
