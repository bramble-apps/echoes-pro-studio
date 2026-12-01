//! A project made in Studio saved as a Logic project: a Logic-made empty project is the
//! starting point (the templates below, each made by Logic 13 and kept without its preview
//! image, undo data or backups), and Save writes the project into it the way it writes an
//! opened one (save.rs, writeback.rs), so there is one writer.
//!
//! - The template: Logic's New Project ▸ Empty Project (E00, one software-instrument track).
//!   The project's other tracks are added by save.rs as for opened projects (newtrack.rs: new
//!   software-instrument and audio tracks, then the order); drummer tracks are named in the
//!   report. (Logic's N01 / N02 saves were templates for two-track projects; Logic refused
//!   those packages, W01 / W02, most likely because their undo chunks (USEl) were cut out.)
//! - Fresh identity: every channel strip / track UUID (version 1, as Logic makes them) is
//!   replaced by a new one wherever it appears (ProjectData, and the DisplayState files, which
//!   name some as text); the package and alternative get the project's name.
//! - A model for new MIDI regions: save.rs writes a new MIDI region as a copy of one of the
//!   project's own; an empty project has none, so Logic's own empty region (E01's MSeq / Trak /
//!   EvSq and its placement) is put in for the save and taken out after it (`drop_model`).

use std::path::{Path, PathBuf};

use crate::chunks;
use crate::project::{Project, TrackKind};

/// One Logic-made empty project.
pub struct Template {
    pub name: &'static str,
    /// Its tracks' kinds, in order.
    pub kinds: &'static [TrackKind],
    pub data: &'static [u8],
    meta: &'static [u8],
    display: &'static [u8],
    display_archive: &'static [u8],
}

macro_rules! template {
    ($dir:literal, $name:literal, $kinds:expr) => {
        Template {
            name: $name,
            kinds: $kinds,
            data: crate::tpl!(concat!("new-project/", $dir, "/ProjectData")),
            meta: crate::tpl!(concat!("new-project/", $dir, "/MetaData.plist")),
            display: crate::tpl!(concat!("new-project/", $dir, "/DisplayState.plist")),
            display_archive: crate::tpl!(concat!("new-project/", $dir, "/DisplayStateArchive")),
        }
    };
}

pub static TEMPLATES: std::sync::LazyLock<[Template; 1]> = std::sync::LazyLock::new(|| {
    let mut t = template!("1-instrument", "Empty Project", &[TrackKind::Instrument]);
    // (no captured template installed: Studio's own empty project, genproj.rs; no DisplayState,
    // Logic lays the windows out itself)
    if t.data.is_empty() {
        t.data = Box::leak(crate::genproj::project_data(0x0E01_1E55).into_boxed_slice());
    }
    if t.meta.is_empty() {
        t.meta = Box::leak(crate::genproj::meta_plist().into_boxed_slice());
    }
    [t]
});

/// Logic's empty MIDI region (E01): its MSeq, Trak and EvSq chunks, then its 80-byte placement
/// record in the track folder's event list (EvSq 0x40000).
const REGION_MODEL: &[u8] = include_bytes!("../assets/new-project/region-model.bin");
const MODEL_PLACEMENT: usize = 80;
/// The track folder that holds the MIDI regions' placements.
const FOLDER: u32 = 0x4_0000;

/// What ProjectInformation.plist says for a Logic 13 project (as E00 has it).
const SAVED_FROM: &str = "Logic Pro Creator Studio 13.0 (7801)";

// --- choosing --------------------------------------------------------------------------------

/// Which of the project's tracks the template's tracks stand for: for each template track, the
/// project track (index) it becomes, taken in order (a project track of the same kind after the
/// previous one), or None.
pub fn assign(kinds: &[TrackKind], tracks: &[TrackKind]) -> Vec<Option<usize>> {
    let mut next = 0;
    kinds
        .iter()
        .map(|k| {
            let i = (next..tracks.len()).find(|&i| tracks[i] == *k)?;
            next = i + 1;
            Some(i)
        })
        .collect()
}

/// The template for a project with these track kinds: the one covering the most tracks with
/// none of its own left over; the plain empty project when none does better.
pub fn choose(tracks: &[TrackKind]) -> usize {
    let mut best = (0usize, 0usize);
    for (k, t) in TEMPLATES.iter().enumerate() {
        let a = assign(t.kinds, tracks);
        let covered = a.iter().flatten().count();
        if a.iter().all(Option::is_some) && covered > best.1 {
            best = (k, covered);
        }
    }
    best.0
}

// --- fresh identity --------------------------------------------------------------------------

/// The version-1 UUIDs in `data` (as Logic writes them: time-based, variant 10): runs of 16
/// bytes with the version nibble 1 and the variant bits, kept when at least three share their
/// time_mid (Logic makes a project's UUIDs within minutes; a chance match among other bytes
/// stands alone).
pub fn uuids(data: &[u8]) -> Vec<[u8; 16]> {
    let mut found: Vec<[u8; 16]> = Vec::new();
    for o in 0..data.len().saturating_sub(15) {
        let w = &data[o..o + 16];
        if w[6] >> 4 == 1 && w[8] & 0xC0 == 0x80 && w[6..8] == [0x11, 0xF1] && w.iter().filter(|b| **b != 0).count() >= 10 {
            let u: [u8; 16] = w.try_into().unwrap_or_default();
            if !found.contains(&u) {
                found.push(u);
            }
        }
    }
    let mid = |u: &[u8; 16]| [u[4], u[5]];
    let counts = |m: [u8; 2]| found.iter().filter(|u| mid(u) == m).count();
    found.iter().copied().filter(|u| counts(mid(u)) >= 3).collect()
}

/// A new version-1 UUID: now (100 ns since 1582-10-15) plus `n`, a random clock sequence and
/// a random node (multicast bit set, as for a node that isn't a network address).
pub fn fresh_v1(n: u64, salt: u64) -> [u8; 16] {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos() as u64 / 100);
    let t = now + 0x01B2_1DD2_1381_4000 + n;
    let r = crate::writeback::fresh_uuid(salt ^ n.wrapping_mul(0x2545_F491_4F6C_DD1D));
    let mut u = [0u8; 16];
    u[..4].copy_from_slice(&(t as u32).to_be_bytes());
    u[4..6].copy_from_slice(&((t >> 32) as u16).to_be_bytes());
    u[6..8].copy_from_slice(&(0x1000 | ((t >> 48) as u16 & 0x0FFF)).to_be_bytes());
    u[8] = 0x80 | (r[8] & 0x3F);
    u[9] = r[9];
    u[10..16].copy_from_slice(&r[10..16]);
    u[10] |= 0x01;
    u
}

fn text_form(u: &[u8; 16]) -> String {
    let h: String = u.iter().map(|b| format!("{b:02X}")).collect();
    format!("{}-{}-{}-{}-{}", &h[..8], &h[8..12], &h[12..16], &h[16..20], &h[20..])
}

fn replace_all(buf: &mut [u8], from: &[u8], to: &[u8]) -> usize {
    let mut n = 0;
    let mut o = 0;
    while o + from.len() <= buf.len() {
        if &buf[o..o + from.len()] == from {
            buf[o..o + from.len()].copy_from_slice(to);
            n += 1;
            o += from.len();
        } else {
            o += 1;
        }
    }
    n
}

/// Every UUID of `files[0]` (the ProjectData) replaced by a fresh one in all the files: as its
/// 16 bytes and as text (upper and lower case; the same length, so binary plists stay valid).
/// Returns how many were replaced.
pub fn refresh_ids(files: &mut [&mut Vec<u8>], salt: u64) -> usize {
    let old = uuids(files[0]);
    for (k, u) in old.iter().enumerate() {
        let new = fresh_v1(k as u64, salt);
        for f in files.iter_mut() {
            replace_all(f, u, &new);
            let (a, b) = (text_form(u), text_form(&new));
            replace_all(f, a.as_bytes(), b.as_bytes());
            replace_all(f, a.to_lowercase().as_bytes(), b.to_lowercase().as_bytes());
        }
    }
    old.len()
}

// --- the MIDI region model ---------------------------------------------------------------------

fn split_chunks(raw: &[u8]) -> Vec<&[u8]> {
    let mut out = Vec::new();
    let mut p = 0;
    while p + 36 <= raw.len() {
        let n = u64::from_le_bytes(raw[p + 28..p + 36].try_into().unwrap_or_default()) as usize;
        out.push(&raw[p..(p + 36 + n).min(raw.len())]);
        p += 36 + n;
    }
    out
}

fn with_body(header: &[u8], body: Vec<u8>) -> Vec<u8> {
    let mut data = header[..24].to_vec();
    data[0x10..0x14].copy_from_slice(&(body.len() as u32).to_le_bytes());
    data.extend(body);
    data
}

/// `data` with Logic's empty MIDI region in it (on the track with channel object `channel`,
/// row `row`), so save.rs has a region to model new ones on; the model's sequence id. None when
/// the file has no track folder to put it in.
pub fn with_region_model(data: &[u8], channel: u32, row: u32) -> Option<(Vec<u8>, u32)> {
    let cs = chunks::walk(data).ok()?;
    let seqs = |c: &chunks::Chunk| c.is("MSeq") || c.is("Trak") || c.is("EvSq");
    // (Logic numbers a new sequence with the first free id: E01's region took 0x1C0000, right
    // after the track sequences, below the high ids of the project's own sequences)
    let used: std::collections::HashSet<u32> = cs.iter().filter(|c| seqs(c)).map(|c| c.id & 0xFFFF_0000).collect();
    let id = (1..0x4000u32).map(|k| k << 18).find(|i| !used.contains(i))?;
    let top = used.iter().copied().filter(|&u| u < id).max()?;
    let after = cs.iter().rposition(|c| c.is("EvSq") && c.id & 0xFFFF_0000 == top)?;
    let folder = cs.iter().rposition(|c| c.is("EvSq") && c.id == FOLDER)?;
    let (tri, pl) = REGION_MODEL.split_at(REGION_MODEL.len() - MODEL_PLACEMENT);
    let mut rec = pl.to_vec();
    rec[16..20].copy_from_slice(&channel.to_le_bytes());
    rec[20..22].copy_from_slice(&(row as u16).to_le_bytes());
    rec[32..36].copy_from_slice(&(id >> 16).to_le_bytes());
    let mut body = Vec::with_capacity(data.len() + REGION_MODEL.len());
    for (i, c) in cs.iter().enumerate() {
        if i == folder {
            let p = c.payload;
            let end = p.len().saturating_sub(16);
            let mut np = p[..end].to_vec();
            np.extend(&rec);
            np.extend(&p[end..]);
            let mut h = c.raw[..36].to_vec();
            h[28..36].copy_from_slice(&(np.len() as u64).to_le_bytes());
            body.extend(h);
            body.extend(np);
        } else {
            body.extend(c.raw);
        }
        if i == after {
            for ch in split_chunks(tri) {
                let mut x = ch.to_vec();
                x[8..12].copy_from_slice(&id.to_le_bytes());
                body.extend(x);
            }
        }
    }
    Some((with_body(data, body), id))
}

/// The region model's sequence (MSeq / Trak / EvSq with id `id`) taken out again after the
/// save, when nothing places it.
pub fn drop_model(data: &[u8], id: u32) -> Vec<u8> {
    let Ok(cs) = chunks::walk(data) else { return data.to_vec() };
    let placed = cs.iter().filter(|c| c.is("EvSq")).any(|c| crate::events::records(c.payload).iter().filter_map(crate::events::placement).any(|pl| pl.sequence.map(|s| s << 16) == Some(id)));
    if placed {
        return data.to_vec();
    }
    let body: Vec<u8> = cs.iter().filter(|c| !((c.is("MSeq") || c.is("Trak") || c.is("EvSq")) && c.id == id)).flat_map(|c| c.raw.iter().copied()).collect();
    with_body(data, body)
}

// --- the package -------------------------------------------------------------------------------

/// A new package made from template `k`: what Save then writes into.
pub struct Made {
    /// The alternative's folder (Alternatives/000).
    pub alt: PathBuf,
    /// Its ProjectData (with the region model in when `model` is set).
    pub data: Vec<u8>,
    /// The template's project as read (what the save compares against).
    pub template: Project,
    /// The region model's sequence id, for `drop_model` after the save.
    pub model: Option<u32>,
}

fn info_plist(name: &str, folder: bool) -> plist::Dictionary {
    let mut d = plist::Dictionary::new();
    d.insert("HasProjectFolder".into(), plist::Value::Boolean(folder));
    let mut v = plist::Dictionary::new();
    v.insert("0".into(), plist::Value::String(name.into()));
    d.insert("VariantNames".into(), plist::Value::Dictionary(v));
    let mut v2 = plist::Dictionary::new();
    v2.insert("0".into(), plist::Value::String("{PROJECT_NAME}".into()));
    d.insert("VariantNamesV2".into(), plist::Value::Dictionary(v2));
    d.insert("LastSavedFrom".into(), plist::Value::String(SAVED_FROM.into()));
    d.insert("WasOnceSavedFromLPX".into(), plist::Value::Boolean(true));
    d.insert("projectAssetFlags".into(), plist::Value::Integer(8201.into()));
    d.insert("BundleVersion".into(), plist::Value::Real(2.0));
    d
}

fn write_package(dest: &Path, name: &str, folder: bool, files: &[(&str, &[u8])]) -> std::io::Result<PathBuf> {
    if dest.exists() {
        return Err(std::io::Error::other(format!("{} exists", dest.display())));
    }
    let alt = dest.join("Alternatives/000");
    std::fs::create_dir_all(&alt)?;
    std::fs::create_dir_all(dest.join("Resources"))?;
    plist::Value::Dictionary(info_plist(name, folder)).to_file_binary(dest.join("Resources/ProjectInformation.plist")).map_err(std::io::Error::other)?;
    for (f, b) in files.iter().filter(|(_, b)| !b.is_empty()) {
        std::fs::write(alt.join(f), b)?;
    }
    Ok(alt)
}

/// A new package at `dest` (a `.logicx`) from template `k`, with fresh UUIDs, named `name`
/// (`folder`: organized as a project folder). With `region_model`, Logic's empty MIDI region is
/// in its ProjectData for the save (see `with_region_model`).
pub fn create(dest: &Path, name: &str, k: usize, folder: bool, region_model: bool) -> std::io::Result<Made> {
    let t = &TEMPLATES[k.min(TEMPLATES.len() - 1)];
    if t.data.is_empty() {
        return Err(std::io::Error::other("The new-project template isn't installed (see lg_core::tpl)"));
    }
    let (mut data, mut ds, mut dsa) = (t.data.to_vec(), t.display.to_vec(), t.display_archive.to_vec());
    let salt = name.bytes().fold(dest.as_os_str().len() as u64, |h, b| h.wrapping_mul(131).wrapping_add(b as u64));
    refresh_ids(&mut [&mut data, &mut ds, &mut dsa], salt);
    let template = crate::project::read_project_data(&data).map_err(|e| std::io::Error::other(format!("{e:?}")))?;
    let mut model = None;
    if region_model {
        let (c, r) = template.tracks.iter().find(|t| t.kind == TrackKind::Instrument).map_or((0, 1), |t| (t.channel, t.row));
        if let Some((d, id)) = with_region_model(&data, c, r) {
            data = d;
            model = Some(id);
        }
    }
    let alt = write_package(dest, name, folder, &[("ProjectData", &data), ("MetaData.plist", t.meta), ("DisplayState.plist", &ds), ("DisplayStateArchive", &dsa)])?;
    let mut template = crate::project::read_project_data(&data).map_err(|e| std::io::Error::other(format!("{e:?}")))?;
    // (the sample rate is in the MetaData summary: 48 kHz in every template)
    if let Ok(plist::Value::Dictionary(m)) = plist::Value::from_reader(std::io::Cursor::new(t.meta)) {
        template.sample_rate = m.get("SampleRate").and_then(|v| v.as_signed_integer()).unwrap_or(48000) as u32;
    }
    template.path = dest.to_path_buf();
    template.name = name.to_string();
    Ok(Made { alt, data, template, model })
}

/// A new package at `dest` around a ProjectData that isn't a template's (a GarageBand
/// project's Logic model): Logic's MetaData.plist summary (save.rs's update_metadata then follows
/// the song), no DisplayState (Logic lays the windows out itself).
/// `sample_rate`: the project's (a GarageBand project's 44.1 kHz; 0 keeps the template's).
pub fn create_with_data(dest: &Path, name: &str, data: &[u8], tracks: usize, folder: bool, sample_rate: u32) -> std::io::Result<PathBuf> {
    let mut meta = match plist::Value::from_reader(std::io::Cursor::new(TEMPLATES[0].meta)) {
        Ok(plist::Value::Dictionary(d)) => d,
        _ => plist::Dictionary::new(),
    };
    meta.insert("NumberOfTracks".into(), plist::Value::Integer((tracks as i64).into()));
    if sample_rate > 0 {
        meta.insert("SampleRate".into(), plist::Value::Integer((sample_rate as i64).into()));
    }
    let mut mb = Vec::new();
    plist::Value::Dictionary(meta).to_writer_binary(&mut mb).map_err(std::io::Error::other)?;
    write_package(dest, name, folder, &[("ProjectData", data), ("MetaData.plist", &mb)])
}

/// The project laid onto the template: the template's tracks take the project tracks they
/// stand for (`assign`: their channel objects, rows and, when the project's track has none of
/// its own, plug-ins); the project's other tracks are new tracks (channel 0); regions are new
/// (no source in the file); the mixer and plug-in list are the template's (the app gives its
/// own state to it before the save). Returns what can't be expressed this way.
pub fn adopt(p: &mut Project, template: &Project) -> Vec<String> {
    let mut left = Vec::new();
    let kinds: Vec<TrackKind> = p.tracks.iter().map(|t| t.kind).collect();
    let tk: Vec<TrackKind> = template.tracks.iter().map(|t| t.kind).collect();
    let a = assign(&tk, &kinds);
    for t in p.tracks.iter_mut() {
        t.channel = 0;
        for r in t.regions.iter_mut() {
            r.source = None;
            r.origin = None;
        }
    }
    for (j, i) in a.iter().enumerate() {
        let tt = &template.tracks[j];
        match i {
            Some(i) => {
                let t = &mut p.tracks[*i];
                t.channel = tt.channel;
                t.row = tt.row;
                if t.plugins.is_empty() {
                    t.plugins = tt.plugins.clone();
                }
            }
            None => left.push(format!("the template's track “{}” (no track of this project stands for it)", tt.name)),
        }
    }
    p.mixer = template.mixer.clone();
    p.mixer.track_group = vec![0; p.tracks.len()];
    p.plugins = template.plugins.clone();
    if p.sample_rate != template.sample_rate && p.sample_rate != 0 && template.sample_rate != 0 {
        left.push(format!("sample rate {} Hz (the Logic file is at {} Hz)", p.sample_rate, template.sample_rate));
    }
    if template.sample_rate != 0 {
        p.sample_rate = template.sample_rate;
    }
    left
}

/// Everything at once (tests, examples; the app does these steps itself around its own state):
/// `p` saved as a new Logic project at `dest`. Returns the save's report and the project as
/// laid onto the template (its tracks' channel objects are the file's).
pub fn save_new(p: &Project, dest: &Path, folder: bool) -> Result<(crate::save::Saved, Project), String> {
    let name = dest.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| "Untitled".into());
    let kinds: Vec<TrackKind> = p.tracks.iter().map(|t| t.kind).collect();
    let midi = p.tracks.iter().any(|t| t.regions.iter().any(|r| r.audio.is_none()));
    let made = create(dest, &name, choose(&kinds), folder, midi).map_err(|e| e.to_string())?;
    let mut q = p.clone();
    q.name = name;
    q.path = dest.to_path_buf();
    let mut left = adopt(&mut q, &made.template);
    let mut saved = crate::save::save(&q, &made.data).map_err(|e| format!("{e:?}"))?;
    if let Some(id) = made.model {
        saved.data = drop_model(&saved.data, id);
    }
    std::fs::write(made.alt.join("ProjectData"), &saved.data).map_err(|e| e.to_string())?;
    crate::save::update_metadata(&made.alt, &q);
    for &(i, c, r) in &saved.channels {
        q.tracks[i].channel = c;
        q.tracks[i].row = r;
    }
    left.append(&mut saved.left_out);
    saved.left_out = left;
    Ok((saved, q))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::events::Note;
    use crate::project::{Region, Track};

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("lg-newproj-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn track(name: &str, kind: TrackKind) -> Track {
        Track { name: name.into(), kind, channel: 0x5C, row: 1, regions: Vec::new(), volume_db: 0.0, pan: 0.0, mute: false, solo: false, plugins: Vec::new(), automation: Vec::new(), extra: Default::default() }
    }

    fn untitled() -> Project {
        Project { name: "Untitled".into(), tempo: 120.0, signature: (4, 4), key: "C major".into(), sample_rate: 48000, tracks: vec![track("Deluxe Classic", TrackKind::Instrument)], ..Default::default() }
    }

    /// S02: tempo 96, D minor, one 4-bar MIDI region "Scratch" with 8 notes.
    pub fn scratch() -> Project {
        let mut p = untitled();
        p.tempo = 96.0;
        p.tempo_map = vec![(0, 96.0)];
        p.key = "D minor".into();
        let notes: Vec<Note> = (0..8).map(|i| Note { channel: 0, pitch: [62, 65, 69, 72, 74, 72, 69, 65][i], velocity: 80 + i as u8, pos: i as u32 * 1920, len: 960, muted: false }).collect();
        p.tracks[0].regions.push(Region { name: "Scratch".into(), start: 0, length: 4 * 3840, notes, audio: None, muted: false, source: None, origin: None, props: Default::default(), ext: Default::default() });
        p
    }

    /// The Mac's S02: the region read 15 ticks long without MIDI region parameters (its MSeq's
    /// length @0x80 was 0): the region's own length and start now go into its MSeq.
    #[test]
    fn a_new_region_has_its_length() {
        let d = tmp("s02len");
        let (_, _) = save_new(&scratch(), &d.join("S02.logicx"), false).unwrap();
        let data = std::fs::read(d.join("S02.logicx/Alternatives/000/ProjectData")).unwrap();
        let m = chunks::walk(&data).unwrap().into_iter().filter(|c| c.is("MSeq") && chunks::short_string(c.payload, 16).as_deref() == Some("Scratch")).last().expect("the region's MSeq");
        // (a 7-letter name padded to 8: the fields 6 bytes earlier than with "Deluxe Classic";
        // the Mac's S02-v3, 7 earlier, read 60 ticks)
        assert_eq!((m.u32_at(0x80 - 6), m.u32_at(0x124 - 6)), (Some(4 * 3840), Some(0)));
        assert_eq!(m.payload[18 + 7], 0, "the pad byte");
        let back = crate::project::read_project_data(&data).unwrap();
        assert_eq!(back.tracks[0].regions[0].length, 4 * 3840);
        let _ = std::fs::remove_dir_all(&d);
    }

    fn census(data: &[u8]) -> std::collections::BTreeMap<String, usize> {
        let mut m = std::collections::BTreeMap::new();
        for c in chunks::walk(data).unwrap() {
            *m.entry(c.tag_str()).or_insert(0) += 1;
        }
        m
    }

    #[test]
    fn templates_are_logic_files_with_their_tracks() {
        for t in TEMPLATES.iter() {
            let p = crate::project::read_project_data(t.data).unwrap();
            let kinds: Vec<TrackKind> = p.tracks.iter().map(|t| t.kind).collect();
            assert_eq!(kinds, t.kinds, "{}", t.name);
            assert!(chunks::walk(t.data).unwrap().iter().all(|c| !c.is("USEl")), "no undo data in {}", t.name);
        }
    }

    #[test]
    fn fresh_uuids_everywhere_they_appear() {
        let t = &TEMPLATES[0];
        let old = uuids(t.data);
        assert_eq!(old.len(), 142, "E00's strip / track UUIDs");
        let (mut d, mut ds, mut dsa) = (t.data.to_vec(), t.display.to_vec(), t.display_archive.to_vec());
        assert_eq!(refresh_ids(&mut [&mut d, &mut ds, &mut dsa], 7), 142);
        for u in &old {
            assert!(!d.windows(16).any(|w| w == u));
            assert!(!ds.windows(36).any(|w| w == text_form(u).as_bytes()));
        }
        assert_eq!(d.len(), t.data.len());
        assert!(plist::Value::from_reader(std::io::Cursor::new(&ds)).is_ok(), "DisplayState still a plist");
        assert_eq!(census(&d), census(t.data));
        // the project reads as before: same tracks, strips named by the new UUIDs
        let p = crate::project::read_project_data(&d).unwrap();
        let q = crate::project::read_project_data(t.data).unwrap();
        assert_eq!(p.tracks.len(), q.tracks.len());
        assert_eq!(p.mixer.strips.len(), q.mixer.strips.len());
        assert_eq!(p.mixer.track_strip, q.mixer.track_strip);
        let a = fresh_v1(0, 1);
        assert_eq!(a[6] >> 4, 1);
        assert_eq!(a[8] & 0xC0, 0x80);
    }

    #[test]
    fn the_region_model_goes_in_and_out() {
        let d = TEMPLATES[0].data;
        let p = crate::project::read_project_data(d).unwrap();
        let (with, id) = with_region_model(d, p.tracks[0].channel, p.tracks[0].row).unwrap();
        let q = crate::project::read_project_data(&with).unwrap();
        assert_eq!(q.tracks[0].regions.len(), 1, "Logic's empty region on the track");
        assert_eq!(id, 0x1C_0000, "after E00's sequences, as Logic numbered it in E01");
        assert_eq!(drop_model(&{
            // (unplaced: the folder's record removed)
            let mut x = q.clone();
            x.tracks[0].regions.clear();
            crate::save::save(&x, &with).unwrap().data
        }, id).len(), d.len());
    }

    #[test]
    fn an_empty_new_project_saves_as_the_template() {
        let dir = tmp("s01");
        let dest = dir.join("S01.logicx");
        let (s, _) = save_new(&untitled(), &dest, false).unwrap();
        assert!(s.left_out.is_empty() && s.unsaved.is_empty(), "{:?} {:?}", s.left_out, s.unsaved);
        let data = std::fs::read(dest.join("Alternatives/000/ProjectData")).unwrap();
        assert_eq!(census(&data), census(TEMPLATES[0].data), "the same chunk kinds and counts as E00");
        let p = crate::open(&dest).unwrap();
        assert_eq!(p.tracks.len(), 1);
        assert_eq!(p.tracks[0].name, "Deluxe Classic");
        assert_eq!(crate::package::list(&dest)[0].name, "S01");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_new_project_reads_back_as_it_was_made() {
        let dir = tmp("s02");
        let dest = dir.join("S02.logicx");
        let mut p = scratch();
        p.tracks[0].name = "Scratch Keys".into();
        p.tracks[0].volume_db = -6.0;
        p.tracks[0].pan = 0.25;
        p.signature = (3, 4);
        p.markers = vec![crate::markers::Marker::new(3840 * 2, "Verse")];
        let (s, _) = save_new(&p, &dest, false).unwrap();
        assert!(s.unsaved.is_empty(), "{:?}", s.unsaved);
        let r = crate::open(&dest).unwrap();
        assert_eq!(r.tempo, 96.0);
        assert_eq!(r.key, "D minor");
        assert_eq!(r.signature, (3, 4));
        assert_eq!(r.tracks.len(), 1);
        let t = &r.tracks[0];
        assert_eq!(t.name, "Scratch Keys");
        assert!((t.volume_db - -6.0).abs() < 0.5, "{}", t.volume_db);
        assert!((t.pan - 0.25).abs() < 0.03, "{}", t.pan);
        assert_eq!(t.regions.len(), 1);
        let g = &t.regions[0];
        assert_eq!(g.name, "Scratch");
        assert_eq!(g.start, 0);
        let want: Vec<(u8, u8, u32, u32)> = p.tracks[0].regions[0].notes.iter().map(|n| (n.pitch, n.velocity, n.pos, n.len)).collect();
        let got: Vec<(u8, u8, u32, u32)> = g.notes.iter().map(|n| (n.pitch, n.velocity, n.pos, n.len)).collect();
        assert_eq!(got, want);
        assert_eq!(r.markers.iter().map(|m| (m.0, m.1.as_str())).collect::<Vec<_>>(), vec![(7680, "Verse")]);
        // Logic's structure: E00's chunks plus the region's MSeq / Trak / EvSq and the marker's
        let data = std::fs::read(dest.join("Alternatives/000/ProjectData")).unwrap();
        let (a, b) = (census(&data), census(TEMPLATES[0].data));
        assert!(a["MSeq"] > b["MSeq"] && a["EvSq"] > b["EvSq"] && a["Trak"] > b["Trak"]);
        assert_eq!(a.get("USEl"), None);
        // the MetaData summary follows
        let m = plist::Value::from_file(dest.join("Alternatives/000/MetaData.plist")).unwrap();
        let m = m.as_dictionary().unwrap();
        assert_eq!(m.get("BeatsPerMinute").and_then(|v| v.as_real()), Some(96.0));
        assert_eq!(m.get("SongGenderKey").and_then(|v| v.as_string()), Some("minor"));
        // saving it again (as an opened project) keeps it
        let again = crate::save::save(&r, &data).unwrap();
        assert_eq!(again.data, data);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn every_instrument_and_audio_track_is_saved() {
        let dir = tmp("more");
        let dest = dir.join("More.logicx");
        let mut p = untitled();
        p.tracks.push(track("Vocal", TrackKind::Audio));
        p.tracks.push(track("Keys", TrackKind::Instrument));
        p.tracks.push(track("Drums", TrackKind::Drummer));
        p.tracks.push(track("Guitar", TrackKind::Audio));
        let (s, q) = save_new(&p, &dest, false).unwrap();
        assert!(s.left_out.iter().any(|l| l.contains("new track “Drums”")), "{:?}", s.left_out);
        assert_eq!(s.left_out.len(), 1, "{:?}", s.left_out);
        assert_eq!(q.tracks[3].channel, 0);
        let r = crate::open(&dest).unwrap();
        assert_eq!(r.tracks.iter().map(|t| (t.name.as_str(), t.kind)).collect::<Vec<_>>(), vec![("Deluxe Classic", TrackKind::Instrument), ("Vocal", TrackKind::Audio), ("Keys", TrackKind::Instrument), ("Guitar", TrackKind::Audio)]);
        for (k, t) in q.tracks.iter().enumerate().filter(|(_, t)| t.kind != TrackKind::Drummer) {
            assert_eq!(r.tracks.iter().find(|x| x.channel == t.channel).map(|x| x.name.as_str()), Some(p.tracks[k].name.as_str()));
        }
        // saved again as an opened project: nothing added twice
        let data = std::fs::read(dest.join("Alternatives/000/ProjectData")).unwrap();
        let again = crate::save::save(&q, &data).unwrap();
        assert!(again.channels.is_empty());
        assert_eq!(crate::project::read_project_data(&again.data).unwrap().tracks.len(), 4);
        let _ = std::fs::remove_dir_all(dir);
    }
}
