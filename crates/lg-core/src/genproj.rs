//! Studio's own writer for the records of a new project and a new track, so a build without
//! Logic's captured templates (the public source tree has none, see `tpl`) still makes new
//! .logicx projects and adds tracks.
//!
//! Nothing here reads a template file. The records are built from `genproj_skel.rs`, a table of
//! field constants (chunk headers, ids, flags, names, the small decoded fields; UUIDs and every
//! plug-in / Song / text-style body left out) and from this file's code, which writes what the
//! format notes in newtrack.rs / writeback.rs decode: the strip numbers, names and serials, one
//! fresh version-1 UUID for every UUID slot (the same one wherever two records name each other),
//! the Song's object tables, tempo, selected track and key, and the chunk lengths. What isn't
//! decoded (plug-in state, the Song body, Hypr, ScSt, text styles) is written as zeros.
//!
//! Private builds that have the captured files keep using them (byte for byte); these are only
//! the fallback. Read back with `project::read_project_data`, the result is Logic's empty
//! project: one software-instrument track, the Click strip, Stereo Out, the global lists.

use std::collections::HashMap;

pub struct Sk {
    pub tag: [u8; 4],
    pub ver: u16,
    pub idx: u16,
    pub id: u32,
    /// Header bytes 12..28.
    pub h: &'static [u8],
    pub len: usize,
    /// Copies in a row (channel strips of one type: number, name and serial count up).
    pub rep: u16,
    pub num0: u8,
    pub ser0: u16,
    pub pfx: &'static str,
    /// Payload offset that repeats the strip's number (0: none).
    pub numat: u16,
    /// Constant bytes: (payload offset, bytes).
    pub runs: &'static [(u32, &'static [u8])],
    /// UUID slots: (payload offset, UUID index).
    pub uu: &'static [(u32, u16)],
}

use crate::genproj_skel as skel;

struct Uuids {
    salt: u64,
    n: u64,
    map: HashMap<(u16, u16), [u8; 16]>,
}

impl Uuids {
    fn new(salt: u64) -> Self {
        Uuids { salt, n: 0, map: HashMap::new() }
    }
    fn get(&mut self, idx: u16, inst: u16) -> [u8; 16] {
        if let Some(u) = self.map.get(&(idx, inst)) {
            return *u;
        }
        self.n += 1;
        let u = crate::newproj::fresh_v1(self.n, self.salt);
        self.map.insert((idx, inst), u);
        u
    }
}

fn put(b: &mut [u8], o: usize, v: &[u8]) {
    b[o..o + v.len()].copy_from_slice(v);
}

fn header(sk: &Sk, serial: Option<u16>, len: usize) -> Vec<u8> {
    let mut h = vec![0u8; 36];
    h[0..4].copy_from_slice(&[sk.tag[3], sk.tag[2], sk.tag[1], sk.tag[0]]);
    h[4..6].copy_from_slice(&sk.ver.to_le_bytes());
    h[6..8].copy_from_slice(&sk.idx.to_le_bytes());
    h[8..12].copy_from_slice(&sk.id.to_le_bytes());
    h[12..28].copy_from_slice(sk.h);
    if let Some(s) = serial {
        h[14..16].copy_from_slice(&s.to_le_bytes());
    }
    h[28..36].copy_from_slice(&(len as u64).to_le_bytes());
    h
}

fn emit(sk: &Sk, u: &mut Uuids, out: &mut Vec<Vec<u8>>) {
    for r in 0..sk.rep.max(1) {
        let mut pl = vec![0u8; sk.len];
        for (o, b) in sk.runs {
            put(&mut pl, *o as usize, b);
        }
        for (o, i) in sk.uu {
            put(&mut pl, *o as usize, &u.get(*i, r));
        }
        let mut serial = None;
        if sk.rep > 1 {
            pl[6] = sk.num0 + r as u8;
            let name = format!("{} {}", sk.pfx, sk.num0 as u32 + r as u32 + 1);
            put(&mut pl, 61, name.as_bytes());
            if sk.numat > 0 {
                pl[sk.numat as usize] = pl[6];
            }
            serial = Some(sk.ser0 + r);
        }
        let mut c = header(sk, serial, sk.len);
        c.extend(pl);
        out.push(c);
    }
}

fn timestamp(u: &[u8; 16]) -> u64 {
    ((u16::from_be_bytes([u[6], u[7]]) as u64 & 0x0FFF) << 48) | ((u16::from_be_bytes([u[4], u[5]]) as u64) << 32) | u32::from_be_bytes([u[0], u[1], u[2], u[3]]) as u64
}

const TABLE_END: [u8; 8] = [0x23, 0, 0, 0, 0xFF, 0xFF, 0xFF, 0xFF];
const SONG_TABLE_AT: usize = 0xEA8 - 36;

/// The Song's body: what is decoded (see the module note), the two object tables, zeros elsewhere.
fn song(sk: &Sk, u: &mut Uuids) -> Vec<u8> {
    let mut pl = vec![0u8; skel::SONG_LEN];
    put(&mut pl, 0, &[0x23, 0x47, 0xC0, 0xAB, 0xD2, 0x09, 0x18, 0x00, 0x11]);
    // tempo 120 (u32 @0x92 of the chunk, BPM x 10000), the selected channel (Stereo Out's strip
    // sits at 0x58: the instrument track's channel object) and track number, the key
    put(&mut pl, 0x92 - 36, &1_200_000u32.to_le_bytes());
    put(&mut pl, 0x82 - 36, &0x58u32.to_le_bytes());
    put(&mut pl, 0xF6 - 36, &0x1_0001u32.to_le_bytes());
    put(&mut pl, 0xFA - 36, &1u32.to_le_bytes());
    put(&mut pl, 0x3B2 - 36, &0x1_0001u32.to_le_bytes());
    put(&mut pl, 0x39E - 36, &[4, 2, 7, 1]);
    let mut o = SONG_TABLE_AT;
    let mut t2 = Vec::new();
    for (ty, id, ui) in skel::SONG_TABLE {
        let uuid = if *ui == 65535 { [0u8; 16] } else { u.get(*ui, 0) };
        put(&mut pl, o, &ty.to_le_bytes());
        put(&mut pl, o + 4, &id.to_le_bytes());
        put(&mut pl, o + 8, &uuid);
        o += 24;
        let ts = if *ui == 65535 { 0 } else { timestamp(&uuid) };
        t2.push((*ty, *id, ts));
    }
    put(&mut pl, o, &TABLE_END);
    o += 24;
    for (ty, id, ts) in t2 {
        put(&mut pl, o, &ty.to_le_bytes());
        put(&mut pl, o + 4, &id.to_le_bytes());
        put(&mut pl, o + 8, &ts.to_le_bytes());
        o += 16;
    }
    put(&mut pl, o, &TABLE_END);
    let mut c = header(sk, None, pl.len());
    c.extend(pl);
    c
}

/// Logic's empty project's ProjectData (one software-instrument track), UUIDs derived from `salt`.
pub fn project_data(salt: u64) -> Vec<u8> {
    let mut u = Uuids::new(salt);
    let mut cs = Vec::new();
    for sk in skel::PROJECT {
        if &sk.tag == b"Song" {
            cs.push(song(sk, &mut u));
        } else {
            emit(sk, &mut u, &mut cs);
        }
    }
    let body = cs.concat();
    let mut d = vec![0x23, 0x47, 0xC0, 0xAB, 0xD2, 0x09, 0x03, 0x00, 0x04, 0, 0, 0, 0x01, 0, 0x08, 0, 0, 0, 0, 0, 0, 0, 0, 0];
    d[0x10..0x14].copy_from_slice(&(body.len() as u32).to_le_bytes());
    d.extend(body);
    d
}

/// What a new software-instrument track adds (newtrack.rs's `new-track/instrument.bin`): the
/// strip and its five units, the mixer object, the Library patch (GenM), the track's and channel's
/// list records, the "*Automation" sequence, then its 80-byte placement record.
pub fn instrument_track(salt: u64) -> Vec<u8> {
    let mut u = Uuids::new(salt);
    let mut cs = Vec::new();
    for sk in skel::TRACK {
        emit(sk, &mut u, &mut cs);
    }
    // (the instrument unit's plist int that names the strip's mixer object, @0x3A2 of the chunk)
    let unit = &mut cs[3];
    unit[0x3A2] = 0x10;
    unit[0x3A3] = 0x5C;
    let mut b = cs.concat();
    let mut p = vec![0u8; 80];
    for (o, v) in skel::TRACK_PLACEMENT {
        put(&mut p, *o as usize, v);
    }
    b.extend(p);
    b
}

/// Logic's default Compressor unit (an AuCU payload).
pub fn compressor_unit(salt: u64) -> Vec<u8> {
    let mut b = vec![0u8; skel::COMPRESSOR_LEN];
    for (o, v) in skel::COMPRESSOR {
        put(&mut b, *o as usize, v);
    }
    let n = b.len();
    b[n - 0x14..n - 4].copy_from_slice(&crate::newproj::fresh_v1(1, salt)[..16]);
    b
}

/// A new project's MetaData.plist summary (what Logic writes for the empty project).
pub fn meta_plist() -> Vec<u8> {
    use plist::Value::{Array, Boolean, Integer, Real, String as S};
    let mut d = plist::Dictionary::new();
    let ints = [("SurroundModeIndex", 0), ("NumberOfTracks", 1), ("SampleRate", 48000), ("FrameRateIndex", 1), ("SongSignatureNumerator", 4), ("SongSignatureDenominator", 4), ("SignatureKey", 7), ("Version", 3), ("SurroundFormatIndex", 5)];
    for (k, v) in ints {
        d.insert(k.into(), Integer(v.into()));
    }
    for k in ["HasGrid", "isTimeCodeBased", "HasARAPlugins"] {
        d.insert(k.into(), Boolean(false));
    }
    for k in ["SamplerInstrumentsFiles", "QuicksamplerFiles", "AudioFiles", "PlaybackFiles", "UnusedAudioFiles", "ImpulsResponsesFiles", "UltrabeatFiles"] {
        d.insert(k.into(), Array(vec![]));
    }
    d.insert("SongKey".into(), S("C".into()));
    d.insert("SongGenderKey".into(), S("major".into()));
    d.insert("BeatsPerMinute".into(), Real(120.0));
    let mut b = Vec::new();
    plist::Value::Dictionary(d).to_writer_binary(&mut b).expect("a plist writes to memory");
    b
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::project::{read_project_data, TrackKind};

    fn kinds(p: &crate::Project) -> Vec<(String, TrackKind)> {
        p.tracks.iter().map(|t| (t.name.clone(), t.kind)).collect()
    }

    fn shape(d: &[u8]) -> Vec<(String, u16, u16, u32, usize)> {
        crate::chunks::walk(d).unwrap().iter().map(|c| (c.tag_str(), c.version, c.index, c.id, c.payload.len())).collect()
    }

    #[test]
    fn a_new_project_is_made_with_no_template() {
        let d = project_data(7);
        // (the walk must end exactly at the end, and the header names the length)
        let cs = crate::chunks::walk(&d).unwrap();
        assert_eq!(cs.len(), 441);
        assert_eq!(u32::from_le_bytes(d[0x10..0x14].try_into().unwrap()) as usize, d.len() - 24);
        let p = read_project_data(&d).unwrap();
        assert_eq!(p.tempo, 120.0);
        assert_eq!(p.signature, (4, 4));
        assert_eq!(p.tracks.len(), 1);
        assert_eq!(p.tracks[0].kind, TrackKind::Instrument);
        assert_eq!(p.tracks[0].channel, 0x58);
        // strips numbered and named by Studio's own code, one UUID each
        let strips: Vec<_> = cs.iter().filter(|c| crate::newtrack::is_strip(c.raw)).collect();
        assert_eq!(strips.len(), 270);
        assert_eq!(&strips[0].payload[61..68], b"Audio 1");
        assert_eq!(&strips[268].payload[61..70], b"Input 1-2");
        // (the unused Bus strips have no UUID; every strip that has one has its own)
        let own: Vec<_> = strips.iter().filter_map(|c| crate::newtrack::strip_uuid(c.raw)).filter(|u| u.iter().filter(|b| **b != 0).count() >= 10).collect();
        assert!(own.len() >= 8);
        assert_eq!(own.iter().collect::<std::collections::HashSet<_>>().len(), own.len());
        assert_eq!(strips[100].payload[6], 89);
        assert_eq!(strips[100].payload[164], 89);
        assert_eq!(&strips[100].payload[61..67], b"Bus 90");
        // another seed, other UUIDs, same records
        let e = project_data(8);
        assert_eq!(shape(&d), shape(&e));
        assert_ne!(d, e);
        // the Song's tables are sorted by (type, id) and end where Logic's do
        let song = &cs[0];
        assert_eq!(&song.raw[song.raw.len() - 18..song.raw.len() - 10], &TABLE_END[..]);
    }

    #[test]
    fn tracks_are_added_with_no_template() {
        let inst = instrument_track(9);
        assert_eq!(crate::newtrack::split(&inst[..inst.len() - 80]).unwrap().len(), 13);
        let d = project_data(1);
        let d2 = crate::newtrack::add_track_with(&d, TrackKind::Instrument, "Strings", &inst).expect("an instrument track is added");
        let d3 = crate::newtrack::add_track_with(&d2, TrackKind::Audio, "Vocals", &inst).expect("an audio track is added");
        let d4 = crate::newtrack::add_track_with(&d3, TrackKind::Instrument, "Bass", &inst).expect("and one more");
        for (data, n) in [(&d2, 2), (&d3, 3), (&d4, 4)] {
            crate::chunks::walk(data).unwrap();
            assert_eq!(read_project_data(data).unwrap().tracks.len(), n);
        }
        let p = read_project_data(&d4).unwrap();
        let got: Vec<(&str, TrackKind)> = p.tracks.iter().map(|t| (t.name.as_str(), t.kind)).collect();
        assert_eq!(got[1..], [("Strings", TrackKind::Instrument), ("Vocals", TrackKind::Audio), ("Bass", TrackKind::Instrument)]);
        // each new track has its own channel object
        let ch: std::collections::HashSet<u32> = p.tracks.iter().map(|t| t.channel).collect();
        assert_eq!(ch.len(), 4);
    }

    #[test]
    fn a_package_is_written_and_opened_with_no_template() {
        let dir = std::env::temp_dir().join(format!("lg-genproj-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let dest = dir.join("Fresh.logicx");
        let d = project_data(3);
        crate::newproj::create_with_data(&dest, "Fresh", &d, 1, false, 48000).unwrap();
        let p = crate::project::open(&dest).unwrap();
        assert_eq!(kinds(&p).len(), 1);
        assert_eq!(p.tracks[0].kind, TrackKind::Instrument);
        assert_eq!(p.tempo, 120.0);
        assert_eq!(p.sample_rate, 48000);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_default_compressor_is_made_with_no_template() {
        let u = compressor_unit(5);
        assert_eq!(u.len(), 340);
        let pl = crate::plugin::read_unit(&u).expect("the unit reads back");
        assert_eq!(pl.name, "Compressor");
    }

    /// The public build (no `embed-templates`, nothing installed): the ordinary entry points work.
    #[cfg(not(feature = "embed-templates"))]
    #[test]
    fn the_public_build_creates_projects_and_adds_tracks() {
        let dir = std::env::temp_dir().join(format!("lg-genproj-api-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let dest = dir.join("New.logicx");
        let made = crate::newproj::create(&dest, "New", 0, false, true).expect("a new project is created");
        assert_eq!(made.template.tracks.len(), 1);
        let data = std::fs::read(made.alt.join("ProjectData")).unwrap();
        let more = crate::newtrack::add_track(&data, TrackKind::Instrument, "Pad").expect("a track is added");
        assert_eq!(read_project_data(&more).unwrap().tracks.len(), 2);
        assert!(crate::plugin::default_unit("Compressor").is_some());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Where Logic's captured files are installed (private builds), Studio's records have the same
    /// shape: the same chunks in the same order, with the same ids and lengths.
    #[test]
    fn same_shape_as_the_capture_when_there_is_one() {
        let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/assets");
        let Ok(cap) = std::fs::read(format!("{dir}/new-project/1-instrument/ProjectData")) else { return };
        assert_eq!(shape(&project_data(1)), shape(&cap));
        let (a, b) = (read_project_data(&project_data(1)).unwrap(), read_project_data(&cap).unwrap());
        assert_eq!(kinds(&a), kinds(&b));
        assert_eq!(a.tempo, b.tempo);
        let Ok(tr) = std::fs::read(format!("{dir}/new-track/instrument.bin")) else { return };
        let ours = instrument_track(1);
        assert_eq!(ours.len(), tr.len());
        let sh = |b: &[u8]| crate::newtrack::split(&b[..b.len() - 80]).unwrap().iter().map(|c| (c[..4].to_vec(), c.len())).collect::<Vec<_>>();
        assert_eq!(sh(&ours), sh(&tr));
    }
}
