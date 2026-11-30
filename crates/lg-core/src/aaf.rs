//! AAF (Advanced Authoring Format) files, as Logic's File ▸ Export ▸ Project as AAF File… and
//! File ▸ Import ▸ AAF… use them: the project's audio as a composition (one timeline slot per
//! track holding the clips, wrapped in a Mono Audio Gain operation whose Amplitude parameter is
//! the track's volume automation) over master mobs and file source mobs whose WAVE / AIFC
//! descriptors point at the audio files with network locators (external essence, `file://`
//! URLs).
//!
//! The file is a Microsoft Compound File (structured storage, the `cfb` crate) laid out per the
//! public AAF object specification and its structured-storage binding: each object a storage
//! (its class id the entry's CLSID) with a `properties` stream (byte order, version, then the
//! property table and values), strong-reference vectors and sets with an `index` stream, weak
//! references as indexes into the `referenced properties` table, and a MetaDictionary whose
//! class and type definitions are the standard ones (the template `aaf_metadict.bin`, made with
//! pyaaf2 from the specification's definitions). Property ids, class ids and encodings follow
//! that specification; the tests read the files back with pyaaf2's layout too.
//!
//! This module is pure data: a neutral model (`Model`: tracks → clips + volume points) with
//! `write` and `read`.

use std::collections::HashMap;
use std::io::{self, Cursor, Read, Write};
use std::path::{Path, PathBuf};

use cfb::CompoundFile;
use uuid::Uuid;

// ---- the model -------------------------------------------------------------------------------

/// A clip on a track: the audio file, where it sits on the timeline and where in the file it
/// starts, and its length, all in samples at the model's edit rate.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Clip {
    pub file: PathBuf,
    pub start: u64,
    pub offset: u64,
    pub length: u64,
    pub channels: u16,
}

/// A volume automation point: the timeline position (samples) and the linear gain (1 = 0 dB).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct VolPoint {
    pub sample: u64,
    pub gain: f32,
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Track {
    pub name: String,
    pub clips: Vec<Clip>,
    pub volume: Vec<VolPoint>,
    /// Pan automation (`gain` holds the pan: -1 left … 1 right); none: centre, not written.
    pub pan: Vec<VolPoint>,
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Model {
    pub name: String,
    /// Samples per second of every position and length in the model.
    pub edit_rate: u32,
    pub tracks: Vec<Track>,
    /// Clips an import couldn't use (essence embedded in the AAF, or not audio on a file).
    pub skipped: usize,
}

// ---- identifiers and small encodings ---------------------------------------------------------

/// An AUID from its text form as the 16 bytes AAF stores (the GUID's fields little-endian).
fn auid(s: &str) -> [u8; 16] {
    let h: Vec<u8> = s.bytes().filter(|b| *b != b'-').collect();
    let hex = |i: usize| -> u8 { u8::from_str_radix(std::str::from_utf8(&h[i * 2..i * 2 + 2]).unwrap_or("00"), 16).unwrap_or(0) };
    let b: Vec<u8> = (0..16).map(hex).collect();
    let mut o = [0u8; 16];
    o[0..4].copy_from_slice(&[b[3], b[2], b[1], b[0]]);
    o[4..6].copy_from_slice(&[b[5], b[4]]);
    o[6..8].copy_from_slice(&[b[7], b[6]]);
    o[8..16].copy_from_slice(&b[8..16]);
    o
}

/// The class id of an AAF class: 0d010101-0101-<code>00-060e-2b3402060101.
fn class(code: u16) -> [u8; 16] {
    let mut o = auid("0d010101-0101-0000-060e-2b3402060101");
    o[6..8].copy_from_slice(&(code << 8).to_le_bytes());
    o
}

/// The class code of a class id made by `class` (the third group), 0 for any other.
fn code_of(c: &[u8; 16]) -> u16 {
    if c[0..6] == class(0)[0..6] && c[8..16] == class(0)[8..16] {
        u16::from_le_bytes([c[6], c[7]]) >> 8
    } else {
        0
    }
}

mod ids {
    pub const SOUND: &str = "01030202-0200-0000-060e-2b3404010101";
    pub const LEGACY_SOUND: &str = "78e1ebe1-6cef-11d2-807d-006008143e6f";
    pub const AMPLITUDE: &str = "e4962321-2267-11d3-8a4c-0050040ef7d2";
    pub const MONO_GAIN: &str = "9d2ea894-0968-11d3-8a38-0050040ef7d2";
    /// OperationDef_MonoAudioPan and ParameterDef_Pan (AAF's baseline definitions).
    pub const MONO_PAN: &str = "9d2ea893-0968-11d3-8a38-0050040ef7d2";
    pub const PAN: &str = "e4962322-2267-11d3-8a4c-0050040ef7d2";
    pub const LINEAR: &str = "5b6c85a4-0ede-11d3-80a9-006008143e6f";
    pub const EXTERNAL: &str = "4313b572-d8ba-11d2-809b-006008143e6f";
    pub const AAF_CONTAINER: &str = "4313b571-d8ba-11d2-809b-006008143e6f";
    pub const RATIONAL: &str = "03010100-0000-0000-060e-2b3401040101";
    pub const OP_PATTERN: &str = "0d011201-0100-0000-060e-2b3404010105";
    pub const PRODUCT: &str = "5b0f6a1d-3c42-4f0e-9b6e-1d7f3a2c8e41";
    pub const ROOT_CLASS: &str = "b3b398a5-1c90-11d4-8053-080036210804";
}

/// The standard data definitions (id, name, description).
const DATA_DEFS: &[(&str, &str, &str)] = &[
    ("01030202-0100-0000-060e-2b3404010101", "DataDef_Picture", "Picture data"),
    ("01030202-0200-0000-060e-2b3404010101", "DataDef_Sound", "Sound data"),
    ("01030202-0300-0000-060e-2b3404010101", "DataDef_Data", "Data"),
    ("6f3c8ce1-6cef-11d2-807d-006008143e6f", "DataDef_LegacyPicture", "Picture data (legacy)"),
    ("05cba731-1daa-11d3-80ad-006008143e6f", "DataDef_Matte", "Matte data"),
    ("05cba732-1daa-11d3-80ad-006008143e6f", "DataDef_PictureWithMatte", "Picture and Matte data"),
    ("78e1ebe1-6cef-11d2-807d-006008143e6f", "DataDef_LegacySound", "Sound data (legacy)"),
    ("01030201-0100-0000-060e-2b3404010101", "DataDef_Timecode", "Timecode data"),
    ("7f275e81-77e5-11d2-807f-006008143e6f", "DataDef_LegacyTimecode", "Timecode data (legacy)"),
    ("d2bb2af0-d234-11d2-89ee-006097116212", "DataDef_Edgecode", "Edgecode data"),
    ("01030201-1000-0000-060e-2b3404010101", "DataDef_DescriptiveMetadata", "Descriptive metadata"),
    ("01030203-0100-0000-060e-2b3404010105", "DataDef_Auxiliary", "Auxiliary data"),
    ("851419d0-2e4f-11d3-8a5b-0050040ef7d2", "DataDef_Unknown", "Data kind not known"),
];

fn utf16(s: &str) -> Vec<u8> {
    s.encode_utf16().chain(std::iter::once(0)).flat_map(|u| u.to_le_bytes()).collect()
}

fn from_utf16(b: &[u8]) -> String {
    let u: Vec<u16> = b.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).take_while(|u| *u != 0).collect();
    String::from_utf16_lossy(&u)
}

/// The mangled name of a property's storage or index: the name squeezed to `size` characters
/// with the property id (as the AAF SDK does).
fn mangle(name: &str, pid: u16, size: usize) -> String {
    let p = format!("{pid:x}");
    let max = size - p.len() - 2;
    let ch: Vec<char> = name.chars().collect();
    let squeezed: String = if ch.len() <= max {
        name.to_string()
    } else {
        let half = max / 2;
        (0..max).map(|i| if i < half { ch[i] } else if i == half { '-' } else { ch[ch.len() - (max - i)] }).collect()
    };
    format!("{squeezed}-{p}")
}

fn rational(num: i32, den: i32) -> Vec<u8> {
    let mut v = num.to_le_bytes().to_vec();
    v.extend(den.to_le_bytes());
    v
}

fn gcd(a: i64, b: i64) -> i64 {
    if b == 0 { a.abs().max(1) } else { gcd(b, a % b) }
}

/// A weak reference: index into the referenced-properties table, the target's key property and
/// the key.
fn weak(index: u16, key_pid: u16, key: &[u8; 16]) -> Vec<u8> {
    let mut v = index.to_le_bytes().to_vec();
    v.extend(key_pid.to_le_bytes());
    v.push(16);
    v.extend(key);
    v
}

// weak-reference table indexes (see `REF_PATHS`)
const REF_DATADEFS: u16 = 2;
const REF_CONTAINERS: u16 = 3;
const REF_OPERATIONS: u16 = 4;
const REF_INTERPOLATIONS: u16 = 5;

/// The `referenced properties` table: property-id paths from the root that weak references
/// index. 0 and 1 are the MetaDictionary's (class and type definitions) the template uses.
const REF_PATHS: &[&[u16]] = &[&[1, 3], &[1, 4], &[2, 0x3b04, 0x2605], &[2, 0x3b04, 0x2608], &[2, 0x3b04, 0x2603], &[2, 0x3b04, 0x2609]];

/// The year, month, day, hour, minute, second of a Unix time (UTC).
fn civil(secs: u64) -> (u16, u8, u8, u8, u8, u8) {
    let days = (secs / 86_400) as i64;
    let rem = secs % 86_400;
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    (y as u16, m as u8, d as u8, (rem / 3600) as u8, (rem % 3600 / 60) as u8, (rem % 60) as u8)
}

fn timestamp(secs: u64) -> Vec<u8> {
    let (y, mo, d, h, mi, s) = civil(secs);
    let mut v = y.to_le_bytes().to_vec();
    v.extend([mo, d, h, mi, s, 0]);
    v
}

/// Fresh ids (splitmix64 over the clock, the process and a counter).
struct Ids(u64);

impl Ids {
    fn new() -> Ids {
        let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos() as u64).unwrap_or(1);
        Ids(t ^ ((std::process::id() as u64) << 32) ^ 0x9e37_79b9_7f4a_7c15)
    }
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }
    fn guid(&mut self) -> [u8; 16] {
        let mut o = [0u8; 16];
        o[0..8].copy_from_slice(&self.next().to_le_bytes());
        o[8..16].copy_from_slice(&self.next().to_le_bytes());
        o
    }
    /// A basic UMID: the SMPTE label (audio, UUID method), length 13h, instance 0, a material
    /// number.
    fn mob_id(&mut self) -> [u8; 32] {
        let mut o = [0u8; 32];
        o[0..16].copy_from_slice(&[0x06, 0x0a, 0x2b, 0x34, 0x01, 0x01, 0x01, 0x05, 0x01, 0x01, 0x0f, 0x20, 0x13, 0, 0, 0]);
        o[16..32].copy_from_slice(&self.guid());
        o
    }
}

// ---- reading audio file headers ---------------------------------------------------------------

/// What an AAF keeps of an audio file: its kind, format and the header bytes of the WAVE /
/// AIFC descriptor's Summary.
#[derive(Clone, Debug, PartialEq)]
pub struct Probe {
    pub aiff: bool,
    pub rate: u32,
    pub channels: u16,
    pub bits: u16,
    pub frames: u64,
    pub summary: Vec<u8>,
}

fn u32le(b: &[u8], i: usize) -> u32 {
    b.get(i..i + 4).map_or(0, |x| u32::from_le_bytes([x[0], x[1], x[2], x[3]]))
}

fn u16le(b: &[u8], i: usize) -> u16 {
    b.get(i..i + 2).map_or(0, |x| u16::from_le_bytes([x[0], x[1]]))
}

fn u32be(b: &[u8], i: usize) -> u32 {
    b.get(i..i + 4).map_or(0, |x| u32::from_be_bytes([x[0], x[1], x[2], x[3]]))
}

/// The header of a WAVE or AIFF file (the first 64 KB are enough for both).
pub fn probe_bytes(b: &[u8], total_len: u64) -> Option<Probe> {
    if b.len() >= 12 && &b[0..4] == b"RIFF" && &b[8..12] == b"WAVE" {
        let mut i = 12;
        let mut fmt: Option<(usize, usize)> = None;
        let mut data = None;
        while i + 8 <= b.len() {
            let size = u32le(b, i + 4) as usize;
            match &b[i..i + 4] {
                b"fmt " => fmt = Some((i, size)),
                b"data" => {
                    data = Some(size as u64);
                    break;
                }
                _ => {}
            }
            i += 8 + size + (size & 1);
        }
        let (at, size) = fmt?;
        let f = at + 8;
        let channels = u16le(b, f + 2);
        let rate = u32le(b, f + 4);
        let bits = u16le(b, f + 14);
        let bytes = data.unwrap_or(0);
        let bytes = if bytes == 0 || bytes == 0xffff_ffff { total_len.saturating_sub(at as u64) } else { bytes };
        let frame = (channels as u64 * (bits as u64).div_ceil(8)).max(1);
        let mut summary = b"RIFF".to_vec();
        summary.extend(&b[4..8]);
        summary.extend(b"WAVE");
        summary.extend(&b[at..(f + size).min(b.len())]);
        return Some(Probe { aiff: false, rate, channels, bits, frames: bytes / frame, summary });
    }
    if b.len() >= 12 && &b[0..4] == b"FORM" && (&b[8..12] == b"AIFF" || &b[8..12] == b"AIFC") {
        let mut i = 12;
        while i + 8 <= b.len() {
            let size = u32be(b, i + 4) as usize;
            if &b[i..i + 4] == b"COMM" && b.len() >= i + 8 + 18 {
                let c = i + 8;
                let channels = u16::from_be_bytes([b[c], b[c + 1]]);
                let frames = u32be(b, c + 2) as u64;
                let bits = u16::from_be_bytes([b[c + 6], b[c + 7]]);
                let exp = (u16::from_be_bytes([b[c + 8], b[c + 9]]) & 0x7fff) as i32;
                let mant = u64::from_be_bytes([b[c + 10], b[c + 11], b[c + 12], b[c + 13], b[c + 14], b[c + 15], b[c + 16], b[c + 17]]);
                let rate = (mant as f64 * 2f64.powi(exp - 16383 - 63)).round() as u32;
                let mut summary = b"FORM".to_vec();
                summary.extend(&b[4..8]);
                summary.extend(&b[8..12]);
                summary.extend(&b[i..(c + size).min(b.len())]);
                return Some(Probe { aiff: true, rate, channels, bits, frames, summary });
            }
            i += 8 + size + (size & 1);
        }
    }
    None
}

pub fn probe(path: &Path) -> Option<Probe> {
    let mut f = std::fs::File::open(path).ok()?;
    let len = f.metadata().ok()?.len();
    let mut buf = vec![0u8; 65_536.min(len as usize)];
    f.read_exact(&mut buf).ok()?;
    probe_bytes(&buf, len)
}

/// A WAVE Summary (RIFF header and fmt chunk) for a file whose header can't be read.
fn synthetic(rate: u32, channels: u16, frames: u64) -> Probe {
    let bits = 24u16;
    let mut s = b"RIFF".to_vec();
    s.extend(36u32.to_le_bytes());
    s.extend(b"WAVEfmt ");
    s.extend(16u32.to_le_bytes());
    s.extend(1u16.to_le_bytes());
    s.extend(channels.to_le_bytes());
    s.extend(rate.to_le_bytes());
    s.extend((rate * channels as u32 * 3).to_le_bytes());
    s.extend((channels * 3).to_le_bytes());
    s.extend(bits.to_le_bytes());
    Probe { aiff: false, rate, channels, bits, frames, summary: s }
}

// ---- file URLs --------------------------------------------------------------------------------

fn path_url(p: &Path) -> String {
    let s = p.to_string_lossy().replace('\\', "/");
    let mut out = String::from("file://");
    if !s.starts_with('/') {
        out.push('/');
    }
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || b"-._~/:".contains(&b) {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

fn url_path(u: &str, base: &Path) -> PathBuf {
    let u = u.trim();
    let rest = if let Some(r) = u.strip_prefix("file://") {
        // (the host, empty or localhost, is dropped)
        if r.starts_with('/') { r } else { r.find('/').map_or("", |i| &r[i..]) }
    } else if let Some(r) = u.strip_prefix("file:") {
        r
    } else {
        u
    };
    let b = rest.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() {
            if let Ok(v) = u8::from_str_radix(&rest[i + 1..i + 3], 16) {
                out.push(v);
                i += 3;
                continue;
            }
        }
        out.push(b[i]);
        i += 1;
    }
    let mut s = String::from_utf8_lossy(&out).to_string();
    // ("/C:/x": a Windows drive)
    if s.len() > 2 && s.as_bytes()[0] == b'/' && s.as_bytes()[2] == b':' && s.as_bytes()[1].is_ascii_alphabetic() {
        s.remove(0);
    }
    let p = PathBuf::from(s);
    if p.is_absolute() || p.to_string_lossy().chars().nth(1) == Some(':') { p } else { base.join(p) }
}

// ---- the object tree and its storage ---------------------------------------------------------

enum P {
    Data(Vec<u8>),
    Weak(Vec<u8>),
    Strong(&'static str, Box<Obj>),
    Vector(&'static str, Vec<Obj>),
    /// A strong-reference set: the key property, and each element's key.
    Set(&'static str, u16, Vec<(Vec<u8>, Obj)>),
}

struct Obj {
    class: [u8; 16],
    props: Vec<(u16, P)>,
}

impl Obj {
    fn new(code: u16) -> Obj {
        Obj { class: class(code), props: Vec::new() }
    }
    fn data(mut self, pid: u16, d: Vec<u8>) -> Obj {
        self.props.push((pid, P::Data(d)));
        self
    }
    fn text(self, pid: u16, s: &str) -> Obj {
        self.data(pid, utf16(s))
    }
    fn u32(self, pid: u16, v: u32) -> Obj {
        self.data(pid, v.to_le_bytes().to_vec())
    }
    fn i64(self, pid: u16, v: i64) -> Obj {
        self.data(pid, v.to_le_bytes().to_vec())
    }
    fn weak(mut self, pid: u16, d: Vec<u8>) -> Obj {
        self.props.push((pid, P::Weak(d)));
        self
    }
    fn strong(mut self, pid: u16, name: &'static str, o: Obj) -> Obj {
        self.props.push((pid, P::Strong(name, Box::new(o))));
        self
    }
    fn vector(mut self, pid: u16, name: &'static str, v: Vec<Obj>) -> Obj {
        self.props.push((pid, P::Vector(name, v)));
        self
    }
    fn set(mut self, pid: u16, name: &'static str, key_pid: u16, v: Vec<(Vec<u8>, Obj)>) -> Obj {
        self.props.push((pid, P::Set(name, key_pid, v)));
        self
    }
}

type Cf = CompoundFile<Cursor<Vec<u8>>>;

fn put(cf: &mut Cf, path: &str, data: &[u8]) -> io::Result<()> {
    let mut s = cf.create_stream(path)?;
    s.write_all(data)
}

fn emit(cf: &mut Cf, path: &str, o: &Obj) -> io::Result<()> {
    cf.create_storage(path)?;
    cf.set_storage_clsid(path, Uuid::from_bytes_le(o.class))?;
    let mut ents: Vec<(u16, u16, Vec<u8>)> = Vec::new();
    let mut kids: Vec<(String, &Obj)> = Vec::new();
    let mut indexes: Vec<(String, Vec<u8>)> = Vec::new();
    let mut props: Vec<&(u16, P)> = o.props.iter().collect();
    props.sort_by_key(|p| p.0);
    for (pid, p) in props {
        match p {
            P::Data(d) => ents.push((*pid, 0x82, d.clone())),
            P::Weak(d) => ents.push((*pid, 0x02, d.clone())),
            P::Strong(name, c) => {
                let n = mangle(name, *pid, 32);
                ents.push((*pid, 0x22, utf16(&n)));
                kids.push((n, c));
            }
            P::Vector(name, cs) => {
                let n = mangle(name, *pid, 22);
                ents.push((*pid, 0x32, utf16(&n)));
                let mut ix = Vec::new();
                ix.extend((cs.len() as u32).to_le_bytes());
                ix.extend((cs.len() as u32).to_le_bytes());
                ix.extend(0xffff_ffffu32.to_le_bytes());
                for (i, c) in cs.iter().enumerate() {
                    ix.extend((i as u32).to_le_bytes());
                    kids.push((format!("{n}{{{i:x}}}"), c));
                }
                indexes.push((format!("{n} index"), ix));
            }
            P::Set(name, key_pid, cs) => {
                let n = mangle(name, *pid, 22);
                ents.push((*pid, 0x3a, utf16(&n)));
                let key_size = cs.first().map_or(16, |c| c.0.len());
                let mut ix = Vec::new();
                ix.extend((cs.len() as u32).to_le_bytes());
                ix.extend((cs.len() as u32).to_le_bytes());
                ix.extend(0xffff_ffffu32.to_le_bytes());
                ix.extend(key_pid.to_le_bytes());
                ix.push(key_size as u8);
                for (i, (k, c)) in cs.iter().enumerate() {
                    ix.extend((i as u32).to_le_bytes());
                    ix.extend(1u32.to_le_bytes());
                    ix.extend(k);
                    kids.push((format!("{n}{{{i:x}}}"), c));
                }
                indexes.push((format!("{n} index"), ix));
            }
        }
    }
    let mut s = vec![0x4c, 32];
    s.extend((ents.len() as u16).to_le_bytes());
    for (pid, fmt, d) in &ents {
        s.extend(pid.to_le_bytes());
        s.extend(fmt.to_le_bytes());
        s.extend((d.len() as u16).to_le_bytes());
    }
    for (_, _, d) in &ents {
        s.extend(d);
    }
    put(cf, &format!("{path}/properties"), &s)?;
    for (n, c) in kids {
        emit(cf, &format!("{path}/{n}"), c)?;
    }
    for (n, d) in indexes {
        put(cf, &format!("{path}/{n}"), &d)?;
    }
    Ok(())
}

// ---- building the objects --------------------------------------------------------------------

fn sound() -> Vec<u8> {
    weak(REF_DATADEFS, 0x1b01, &auid(ids::SOUND))
}

/// Component: data definition (Sound) and length.
fn component(code: u16, length: u64) -> Obj {
    Obj::new(code).weak(0x0201, sound()).i64(0x0202, length as i64)
}

fn source_clip(length: u64, start: i64, mob: &[u8; 32], slot: u32) -> Obj {
    component(0x11, length).i64(0x1201, start).data(0x1101, mob.to_vec()).u32(0x1102, slot)
}

fn timeline_slot(id: u32, name: &str, rate: u32, segment: Obj) -> Obj {
    Obj::new(0x3b).u32(0x4801, id).text(0x4802, name).i64(0x4b02, 0).data(0x4b01, rational(rate as i32, 1)).strong(0x4803, "Segment", segment)
}

fn mob(code: u16, id: &[u8; 32], name: &str, now: u64, slots: Vec<Obj>) -> Obj {
    Obj::new(code).data(0x4401, id.to_vec()).text(0x4402, name).data(0x4404, timestamp(now)).data(0x4405, timestamp(now)).vector(0x4403, "Slots", slots)
}

fn amplitude_value(num: i32, den: i32) -> Vec<u8> {
    // (an indirect value: byte order, the Rational type's id, the value)
    let mut v = vec![0x4c];
    v.extend(auid(ids::RATIONAL));
    v.extend(rational(num, den));
    v
}

fn definition(code: u16, id: &str, name: &str, desc: &str) -> Obj {
    Obj::new(code).text(0x1b02, name).text(0x1b03, desc).data(0x1b01, auid(id).to_vec())
}

fn dictionary() -> Obj {
    let key = |id: &str| auid(id).to_vec();
    let datas: Vec<(Vec<u8>, Obj)> = DATA_DEFS.iter().map(|(i, n, d)| (key(i), definition(0x1b, i, n, d))).collect();
    let containers = vec![
        (key(ids::EXTERNAL), definition(0x20, ids::EXTERNAL, "ContainerDef_External", "")),
        (key(ids::AAF_CONTAINER), definition(0x20, ids::AAF_CONTAINER, "ContainerDef_AAF", "")),
    ];
    let ops = vec![
        (key(ids::MONO_GAIN), definition(0x1c, ids::MONO_GAIN, "MonoAudioGain", "Mono audio gain").weak(0x1e01, sound()).u32(0x1e07, 1)),
        (key(ids::MONO_PAN), definition(0x1c, ids::MONO_PAN, "MonoAudioPan", "Mono audio pan").weak(0x1e01, sound()).u32(0x1e07, 1)),
    ];
    let params = vec![
        (key(ids::AMPLITUDE), definition(0x1d, ids::AMPLITUDE, "Amplitude", "Amplitude").weak(0x1f01, weak(1, 0x0005, &auid(ids::RATIONAL)))),
        (key(ids::PAN), definition(0x1d, ids::PAN, "Pan", "Pan").weak(0x1f01, weak(1, 0x0005, &auid(ids::RATIONAL)))),
    ];
    let interps = vec![(key(ids::LINEAR), definition(0x21, ids::LINEAR, "LinearInterp", "Linear"))];
    Obj::new(0x22)
        .set(0x2605, "DataDefinitions", 0x1b01, datas)
        .set(0x2608, "ContainerDefinitions", 0x1b01, containers)
        .set(0x2603, "OperationDefinitions", 0x1b01, ops)
        .set(0x2604, "ParameterDefinitions", 0x1b01, params)
        .set(0x2609, "InterpolationDefinitions", 0x1b01, interps)
}

fn locator(url: &str) -> Obj {
    Obj::new(0x32).text(0x4001, url)
}

/// The MetaDictionary template: (kind, path, class or data) entries under /MetaDictionary-1.
fn write_metadict(cf: &mut Cf) -> io::Result<()> {
    let b: &[u8] = include_bytes!("aaf_metadict.bin");
    let root = "/MetaDictionary-1";
    let mut i = 0;
    while i < b.len() {
        let kind = b[i];
        let n = u16le(b, i + 1) as usize;
        let rel = std::str::from_utf8(&b[i + 3..i + 3 + n]).map_err(|_| io::ErrorKind::InvalidData)?;
        i += 3 + n;
        let path = if rel.is_empty() { root.to_string() } else { format!("{root}/{rel}") };
        if kind == 0 {
            let mut c = [0u8; 16];
            c.copy_from_slice(&b[i..i + 16]);
            i += 16;
            cf.create_storage(&path)?;
            cf.set_storage_clsid(&path, Uuid::from_bytes_le(c))?;
        } else {
            let len = u32le(b, i) as usize;
            put(cf, &path, &b[i + 4..i + 4 + len])?;
            i += 4 + len;
        }
    }
    Ok(())
}

/// Writes `model` as an AAF file at `path`; every position and length in the model is in
/// samples at `edit_rate`. The audio files are referenced, not copied.
pub fn write(model: &Model, edit_rate: u32, path: &Path) -> io::Result<()> {
    let bytes = to_bytes(model, edit_rate)?;
    std::fs::write(path, bytes)
}

pub fn to_bytes(model: &Model, edit_rate: u32) -> io::Result<Vec<u8>> {
    let edit_rate = edit_rate.max(1);
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    let mut ids = Ids::new();
    // one file mob and master mob per audio file
    let mut mobs: Vec<([u8; 32], Obj)> = Vec::new();
    let mut masters: HashMap<PathBuf, ([u8; 32], u32)> = HashMap::new();
    for t in &model.tracks {
        for c in &t.clips {
            if masters.contains_key(&c.file) {
                continue;
            }
            let probed = probe(&c.file).unwrap_or_else(|| synthetic(edit_rate, c.channels.max(1), c.offset + c.length));
            let (fid, mid) = (ids.mob_id(), ids.mob_id());
            let name = c.file.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
            let rate = probed.rate.max(1);
            let mut desc = Obj::new(if probed.aiff { 0x26 } else { 0x2c })
                .data(0x3001, rational(rate as i32, 1))
                .i64(0x3002, probed.frames as i64)
                .weak(0x3004, weak(REF_CONTAINERS, 0x1b01, &auid(ids::EXTERNAL)))
                .vector(0x2f01, "Locator", vec![locator(&path_url(&c.file))]);
            desc = desc.data(if probed.aiff { 0x3101 } else { 0x3801 }, probed.summary.clone());
            let file_slot = timeline_slot(1, "", rate, source_clip(probed.frames, 0, &[0u8; 32], 0));
            let file_mob = mob(0x37, &fid, &format!("{name}.file"), now, vec![file_slot]).strong(0x4701, "EssenceDescription", desc);
            let master_slot = timeline_slot(1, "", rate, source_clip(probed.frames, 0, &fid, 1));
            let master = mob(0x36, &mid, &name, now, vec![master_slot]);
            mobs.push((fid, file_mob));
            mobs.push((mid, master));
            masters.insert(c.file.clone(), (mid, rate));
        }
    }
    // the composition
    let mut slots = Vec::new();
    for (ti, t) in model.tracks.iter().enumerate() {
        if t.clips.is_empty() {
            continue;
        }
        let mut clips: Vec<&Clip> = t.clips.iter().collect();
        clips.sort_by_key(|c| c.start);
        let mut comps = Vec::new();
        let mut pos = 0u64;
        for c in clips {
            let (mid, rate) = masters[&c.file];
            let mut start = c.start;
            let mut offset = c.offset;
            let mut length = c.length;
            if start < pos {
                // (overlaps are cut: a sequence plays one clip at a time)
                let cut = pos - start;
                if cut >= length {
                    continue;
                }
                start = pos;
                offset += cut;
                length -= cut;
            }
            if start > pos {
                comps.push(component(0x09, start - pos));
            }
            let src = (offset as f64 * rate as f64 / edit_rate as f64).round() as i64;
            comps.push(source_clip(length, src, &mid, 1));
            pos = start + length;
        }
        if comps.is_empty() {
            continue;
        }
        let seq = component(0x0f, pos).vector(0x1001, "Components", comps);
        // volume (MonoAudioGain, Amplitude) inside, pan (MonoAudioPan, Pan: 0 left … 1 right) around it
        let needs_gain = t.volume.iter().any(|p| (p.gain - 1.0).abs() > 1e-6);
        let segment = if needs_gain && !t.volume.is_empty() { op_group(seq, pos, &t.volume, ids::MONO_GAIN, ids::AMPLITUDE, |g| g) } else { seq };
        let needs_pan = t.pan.iter().any(|p| p.gain.abs() > 1e-6);
        let segment = if needs_pan { op_group(segment, pos, &t.pan, ids::MONO_PAN, ids::PAN, |p| ((p.clamp(-1.0, 1.0) + 1.0) / 2.0)) } else { segment };
        slots.push(timeline_slot(ti as u32 + 1, &t.name, edit_rate, segment));
    }
    let cid = ids.mob_id();
    mobs.push((cid, mob(0x35, &cid, &model.name, now, slots)));
    let content = Obj::new(0x18).set(0x1901, "Mobs", 0x4401, mobs.into_iter().map(|(k, o)| (k.to_vec(), o)).collect());
    let ident = Obj::new(0x30)
        .text(0x3c02, "Bramble Studio")
        .text(0x3c01, "Bramble")
        .text(0x3c04, env!("CARGO_PKG_VERSION"))
        .data(0x3c05, auid(ids::PRODUCT).to_vec())
        .data(0x3c06, timestamp(now))
        .text(0x3c08, std::env::consts::OS)
        .data(0x3c09, ids.guid().to_vec());
    let header = Obj::new(0x2f)
        .strong(0x3b04, "Dictionary", dictionary())
        .strong(0x3b03, "Content", content)
        .data(0x3b09, auid(ids::OP_PATTERN).to_vec())
        .u32(0x3b07, 1)
        .data(0x3b05, vec![1, 2])
        .vector(0x3b06, "IdentificationList", vec![ident])
        .data(0x3b02, timestamp(now))
        .data(0x3b01, vec![0x49, 0x49]);

    let mut cf: Cf = CompoundFile::create_with_version(cfb::Version::V3, Cursor::new(Vec::new()))?;
    cf.set_storage_clsid("/", Uuid::from_bytes_le(auid(ids::ROOT_CLASS)))?;
    write_metadict(&mut cf)?;
    emit(&mut cf, "/Header-2", &header)?;
    let mut refs = vec![0x4c];
    refs.extend((REF_PATHS.len() as u16).to_le_bytes());
    refs.extend((REF_PATHS.iter().map(|p| p.len() as u32 + 1).sum::<u32>()).to_le_bytes());
    for p in REF_PATHS {
        for pid in *p {
            refs.extend(pid.to_le_bytes());
        }
        refs.extend(0u16.to_le_bytes());
    }
    put(&mut cf, "/referenced properties", &refs)?;
    let mut root = vec![0x4c, 32, 2, 0];
    let (a, b) = (utf16("MetaDictionary-1"), utf16("Header-2"));
    root.extend([1, 0, 0x22, 0]);
    root.extend((a.len() as u16).to_le_bytes());
    root.extend([2, 0, 0x22, 0]);
    root.extend((b.len() as u16).to_le_bytes());
    root.extend(a);
    root.extend(b);
    put(&mut cf, "/properties", &root)?;
    cf.flush()?;
    Ok(cf.into_inner().into_inner())
}

/// A linear gain as the numerator and denominator of an AAF rational.
/// An operation group (`op`, its parameter `param`) around `input` of length `pos`: one value
/// (a constant) or a varying value of the points, `value` turning a point into the parameter's.
fn op_group(input: Obj, pos: u64, points: &[VolPoint], op: &str, param: &str, value: impl Fn(f32) -> f32) -> Obj {
    let p = if points.len() == 1 {
        let (n, d) = gain_rational(value(points[0].gain));
        Obj::new(0x3d).data(0x4c01, auid(param).to_vec()).data(0x4d01, amplitude_value(n, d))
    } else {
        let pts: Vec<Obj> = points
            .iter()
            .map(|p| {
                let (n, d) = gain_rational(value(p.gain));
                let at = p.sample.min(pos) as i64;
                let g = gcd(at, pos as i64);
                Obj::new(0x19).data(0x1a03, rational((at / g).min(i32::MAX as i64) as i32, (pos as i64 / g).min(i32::MAX as i64) as i32)).data(0x1a02, amplitude_value(n, d))
            })
            .collect();
        Obj::new(0x3e).weak(0x4e01, weak(REF_INTERPOLATIONS, 0x1b01, &auid(ids::LINEAR))).data(0x4c01, auid(param).to_vec()).vector(0x4e02, "PointList", pts)
    };
    component(0x0a, pos)
        .weak(0x0b01, weak(REF_OPERATIONS, 0x1b01, &auid(op)))
        .vector(0x0b02, "InputSegments", vec![input])
        .set(0x0b03, "Parameters", 0x4c01, vec![(auid(param).to_vec(), p)])
}

fn gain_rational(g: f32) -> (i32, i32) {
    let g = g.clamp(0.0, 1000.0) as f64;
    let den = 100_000i64;
    let num = (g * den as f64).round() as i64;
    let d = gcd(num, den);
    ((num / d) as i32, (den / d) as i32)
}

// ---- reading ----------------------------------------------------------------------------------

#[derive(Clone)]
struct Node {
    path: String,
    class: [u8; 16],
    props: Vec<(u16, u16, Vec<u8>)>,
}

impl Node {
    fn get(&self, pid: u16) -> Option<&[u8]> {
        self.props.iter().find(|p| p.0 == pid).map(|p| p.2.as_slice())
    }
    fn code(&self) -> u16 {
        code_of(&self.class)
    }
    fn i64(&self, pid: u16) -> i64 {
        self.get(pid).filter(|d| d.len() >= 8).map_or(0, |d| i64::from_le_bytes([d[0], d[1], d[2], d[3], d[4], d[5], d[6], d[7]]))
    }
    fn u32(&self, pid: u16) -> u32 {
        self.get(pid).map_or(0, |d| u32le(d, 0))
    }
    fn text(&self, pid: u16) -> String {
        self.get(pid).map(from_utf16).unwrap_or_default()
    }
    /// A rational property as a number (0 when missing).
    fn rate(&self, pid: u16) -> f64 {
        self.get(pid).filter(|d| d.len() >= 8).map_or(0.0, |d| {
            let (n, m) = (i32::from_le_bytes([d[0], d[1], d[2], d[3]]), i32::from_le_bytes([d[4], d[5], d[6], d[7]]));
            if m == 0 { 0.0 } else { n as f64 / m as f64 }
        })
    }
    /// The key of a weak-reference property.
    fn weak_key(&self, pid: u16) -> Option<&[u8]> {
        self.get(pid).filter(|d| d.len() >= 5 + 16).map(|d| &d[5..])
    }
}

struct Rd {
    cf: CompoundFile<Cursor<Vec<u8>>>,
}

impl Rd {
    fn node(&mut self, path: &str) -> io::Result<Node> {
        let class = if path.is_empty() { [0u8; 16] } else { self.cf.entry(path)?.clsid().to_bytes_le() };
        let mut b = Vec::new();
        self.cf.open_stream(format!("{path}/properties"))?.read_to_end(&mut b)?;
        if b.len() < 4 || b[0] != 0x4c {
            return Err(io::Error::new(io::ErrorKind::InvalidData, "unsupported property stream"));
        }
        let n = u16le(&b, 2) as usize;
        let mut props = Vec::new();
        let mut off = 4 + 6 * n;
        for i in 0..n {
            let (pid, fmt, len) = (u16le(&b, 4 + 6 * i), u16le(&b, 6 + 6 * i), u16le(&b, 8 + 6 * i) as usize);
            let d = b.get(off..off + len).ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "short property stream"))?;
            props.push((pid, fmt, d.to_vec()));
            off += len;
        }
        Ok(Node { path: path.to_string(), class, props })
    }

    /// The object a strong-reference property points at.
    fn strong(&mut self, n: &Node, pid: u16) -> Option<Node> {
        let (_, fmt, d) = n.props.iter().find(|p| p.0 == pid)?;
        if *fmt != 0x22 {
            return None;
        }
        self.node(&format!("{}/{}", n.path, from_utf16(d))).ok()
    }

    /// The objects of a strong-reference vector or set property, in order.
    fn list(&mut self, n: &Node, pid: u16) -> Vec<Node> {
        let Some((_, fmt, d)) = n.props.iter().find(|p| p.0 == pid) else { return Vec::new() };
        if *fmt != 0x32 && *fmt != 0x3a {
            return Vec::new();
        }
        let name = from_utf16(d);
        let mut ix = Vec::new();
        if self.cf.open_stream(format!("{}/{name} index", n.path)).and_then(|mut s| s.read_to_end(&mut ix)).is_err() {
            return Vec::new();
        }
        let count = u32le(&ix, 0) as usize;
        let mut keys = Vec::new();
        if *fmt == 0x32 {
            for i in 0..count {
                keys.push(u32le(&ix, 12 + 4 * i));
            }
        } else {
            let size = ix.get(14).copied().unwrap_or(16) as usize;
            for i in 0..count {
                keys.push(u32le(&ix, 15 + i * (8 + size)));
            }
        }
        keys.into_iter().filter_map(|k| self.node(&format!("{}/{name}{{{k:x}}}", n.path)).ok()).collect()
    }
}

struct SlotInfo {
    id: u32,
    name: String,
    rate: f64,
    segment: Option<Node>,
}

struct MobInfo {
    node: Node,
    id: Vec<u8>,
    slots: Vec<SlotInfo>,
}

fn is_sound(n: &Node) -> bool {
    n.weak_key(0x0201).is_some_and(|k| k[..16] == auid(ids::SOUND) || k[..16] == auid(ids::LEGACY_SOUND))
}

/// The channel count of an audio descriptor: from its Summary header, else its Channels.
fn descriptor_channels(d: &Node) -> u16 {
    for pid in [0x3801u16, 0x3101] {
        if let Some(p) = d.get(pid).and_then(|s| probe_bytes(s, 0)) {
            return p.channels;
        }
    }
    let c = d.u32(0x3d01);
    if c > 0 { c as u16 } else { 2 }
}

struct Ctx<'a> {
    rd: Rd,
    mobs: Vec<MobInfo>,
    base: &'a Path,
}

/// What a source reference resolves to: the file, the seconds into it and its channel count.
type Resolved = (PathBuf, f64, u16);

impl Ctx<'_> {
    fn descriptor_locator(&mut self, desc: &Node) -> Option<(String, u16)> {
        let ch = descriptor_channels(desc);
        let mut locs = self.rd.list(desc, 0x2f01);
        if locs.is_empty() {
            // (a multiple descriptor: the locator sits on its file descriptors)
            for sub in self.rd.list(desc, 0x3f01) {
                locs = self.rd.list(&sub, 0x2f01);
                if !locs.is_empty() {
                    return Some((locs[0].text(0x4001), descriptor_channels(&sub)));
                }
            }
            return None;
        }
        Some((locs[0].text(0x4001), ch))
    }

    /// Follows the segment of a master or source mob slot to the clip at `at` units.
    fn follow(&mut self, seg: &Node, at: i64, depth: u32) -> Option<(Vec<u8>, u32, i64, i64)> {
        if depth > 8 {
            return None;
        }
        match seg.code() {
            0x11 => Some((seg.get(0x1101)?.to_vec(), seg.u32(0x1102), seg.i64(0x1201), 0)),
            0x0f => {
                let mut pos = 0i64;
                let comps = self.rd.list(seg, 0x1001);
                let n = comps.len();
                for (i, c) in comps.into_iter().enumerate() {
                    if c.code() == 0x17 {
                        continue;
                    }
                    let len = c.i64(0x0202);
                    if at < pos + len || i + 1 == n {
                        let (id, slot, start, inner) = self.follow(&c, at - pos, depth + 1)?;
                        return Some((id, slot, start, pos + inner));
                    }
                    pos += len;
                }
                None
            }
            0x0a => {
                let first = self.rd.list(seg, 0x0b02).into_iter().next()?;
                self.follow(&first, at, depth + 1)
            }
            _ => None,
        }
    }

    /// The audio file behind slot `slot` of mob `id` at `start` units of that slot (plus
    /// `extra` seconds gathered on the way).
    fn resolve(&mut self, id: &[u8], slot: u32, start: i64, extra: f64, depth: u32) -> Option<Resolved> {
        if depth > 8 || id.iter().all(|b| *b == 0) {
            return None;
        }
        let mi = self.mobs.iter().position(|m| m.id == id)?;
        let (rate, seg) = {
            let s = self.mobs[mi].slots.iter().find(|s| s.id == slot).or_else(|| self.mobs[mi].slots.first())?;
            (s.rate.max(1.0), s.segment.clone())
        };
        if self.mobs[mi].node.code() == 0x37 {
            let node = self.mobs[mi].node.clone();
            if let Some(desc) = self.rd.strong(&node, 0x4701) {
                if let Some((url, ch)) = self.descriptor_locator(&desc) {
                    return Some((url_path(&url, self.base), start as f64 / rate + extra, ch));
                }
            }
        }
        let (nid, nslot, nstart, clip_pos) = self.follow(&seg?, start, 0)?;
        self.resolve(&nid, nslot, nstart, extra + (start - clip_pos) as f64 / rate, depth + 1)
    }

    /// Walks a composition segment from `pos` (slot units): clips and volume. Returns its length.
    fn walk(&mut self, seg: &Node, pos: i64, rate: f64, out: &mut Out, depth: u32) -> i64 {
        let len = seg.i64(0x0202);
        if depth > 12 {
            return len;
        }
        match seg.code() {
            0x0f => {
                let mut p = pos;
                for c in self.rd.list(seg, 0x1001) {
                    if c.code() == 0x17 {
                        continue;
                    }
                    p += self.walk(&c, p, rate, out, depth + 1);
                }
                p - pos
            }
            0x11 => {
                let id = seg.get(0x1101).map(<[u8]>::to_vec).unwrap_or_default();
                match self.resolve(&id, seg.u32(0x1102), seg.i64(0x1201), 0.0, 0) {
                    Some((file, secs, channels)) => out.clips.push((file, pos, secs, len, channels)),
                    None => out.skipped += 1,
                }
                len
            }
            0x0a => {
                for p in self.rd.list(seg, 0x0b03) {
                    let pid = p.get(0x4c01).map(|d| d[..16.min(d.len())].to_vec());
                    let is_pan = pid == Some(auid(ids::PAN).to_vec());
                    if pid != Some(auid(ids::AMPLITUDE).to_vec()) && !is_pan {
                        continue;
                    }
                    // (pan 0 … 1 back to -1 … 1)
                    let dest = if is_pan { &mut out.pan } else { &mut out.volume };
                    let conv = |v: f32| if is_pan { v * 2.0 - 1.0 } else { v };
                    let gain = |d: &[u8]| -> Option<f32> {
                        // (an indirect rational: byte order, type id, numerator, denominator)
                        if d.len() < 25 {
                            return None;
                        }
                        let (n, m) = (i32::from_le_bytes([d[17], d[18], d[19], d[20]]), i32::from_le_bytes([d[21], d[22], d[23], d[24]]));
                        (m != 0).then(|| n as f32 / m as f32)
                    };
                    match p.code() {
                        0x3d => {
                            if let Some(g) = p.get(0x4d01).and_then(gain) {
                                dest.push((pos, conv(g)));
                            }
                        }
                        0x3e => {
                            for cp in self.rd.list(&p, 0x4e02) {
                                let t = cp.rate(0x1a03);
                                if let Some(g) = cp.get(0x1a02).and_then(gain) {
                                    dest.push((pos + (t * len as f64).round() as i64, conv(g)));
                                }
                            }
                        }
                        _ => {}
                    }
                }
                if let Some(first) = self.rd.list(seg, 0x0b02).into_iter().next() {
                    self.walk(&first, pos, rate, out, depth + 1);
                }
                len
            }
            _ => len,
        }
    }
}

#[derive(Default)]
struct Out {
    /// (file, position, seconds into the file, length, channels), position and length in slot units.
    clips: Vec<(PathBuf, i64, f64, i64, u16)>,
    volume: Vec<(i64, f32)>,
    pan: Vec<(i64, f32)>,
    skipped: usize,
}

/// Reads an AAF file: the sound clips of its composition and its volume automation. Relative
/// locators are taken from the file's own folder.
pub fn read(path: &Path) -> io::Result<Model> {
    let bytes = std::fs::read(path)?;
    read_bytes(&bytes, path.parent().unwrap_or(Path::new(".")))
}

pub fn read_bytes(bytes: &[u8], base: &Path) -> io::Result<Model> {
    let bad = |m: &str| io::Error::new(io::ErrorKind::InvalidData, m.to_string());
    let cf = CompoundFile::open(Cursor::new(bytes.to_vec()))?;
    let mut rd = Rd { cf };
    let root = rd.node("")?;
    let header = rd.strong(&root, 2).ok_or_else(|| bad("not an AAF file"))?;
    let content = rd.strong(&header, 0x3b03).ok_or_else(|| bad("no content storage"))?;
    let mut mobs = Vec::new();
    for m in rd.list(&content, 0x1901) {
        let mut slots = Vec::new();
        for s in rd.list(&m, 0x4403) {
            let segment = rd.strong(&s, 0x4803);
            slots.push(SlotInfo { id: s.u32(0x4801), name: s.text(0x4802), rate: s.rate(0x4b01), segment });
        }
        mobs.push(MobInfo { id: m.get(0x4401).map(<[u8]>::to_vec).unwrap_or_default(), node: m, slots });
    }
    let comp = mobs.iter().position(|m| m.node.code() == 0x35).ok_or_else(|| bad("no composition in this AAF file"))?;
    let name = mobs[comp].node.text(0x4402);
    let comp_slots: Vec<(u32, String, f64, Option<Node>)> = mobs[comp].slots.iter().map(|s| (s.id, s.name.clone(), s.rate, s.segment.clone())).collect();
    let mut ctx = Ctx { rd, mobs, base };
    let mut model = Model { name, edit_rate: 0, tracks: Vec::new(), skipped: 0 };
    let mut pending = Vec::new();
    for (id, sname, rate, seg) in comp_slots {
        let Some(seg) = seg else { continue };
        if !is_sound(&seg) || rate <= 0.0 {
            continue;
        }
        let mut out = Out::default();
        ctx.walk(&seg, 0, rate, &mut out, 0);
        model.skipped += out.skipped;
        if model.edit_rate == 0 {
            model.edit_rate = rate.round() as u32;
        }
        pending.push((id, sname, rate, out));
    }
    let er = model.edit_rate.max(1) as f64;
    for (id, sname, rate, out) in pending {
        let conv = |u: i64| -> u64 { (u.max(0) as f64 * er / rate).round() as u64 };
        let clips: Vec<Clip> = out.clips.into_iter().map(|(file, pos, secs, len, channels)| Clip { file, start: conv(pos), offset: (secs.max(0.0) * er).round() as u64, length: conv(len), channels }).collect();
        if clips.is_empty() {
            continue;
        }
        let mut volume: Vec<VolPoint> = out.volume.into_iter().map(|(s, g)| VolPoint { sample: conv(s), gain: g }).collect();
        volume.sort_by_key(|p| p.sample);
        let mut pan: Vec<VolPoint> = out.pan.into_iter().map(|(s, g)| VolPoint { sample: conv(s), gain: g }).collect();
        pan.sort_by_key(|p| p.sample);
        model.tracks.push(Track { name: if sname.is_empty() { format!("Audio {id}") } else { sname }, clips, volume, pan });
    }
    Ok(model)
}

// ---- tests ------------------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    fn wav(rate: u32, channels: u16, bits: u16, frames: u32) -> Vec<u8> {
        let block = channels as u32 * (bits as u32 / 8);
        let mut b = b"RIFF".to_vec();
        b.extend((36 + frames * block).to_le_bytes());
        b.extend(b"WAVEfmt ");
        b.extend(16u32.to_le_bytes());
        b.extend(1u16.to_le_bytes());
        b.extend(channels.to_le_bytes());
        b.extend(rate.to_le_bytes());
        b.extend((rate * block).to_le_bytes());
        b.extend((block as u16).to_le_bytes());
        b.extend(bits.to_le_bytes());
        b.extend(b"data");
        b.extend((frames * block).to_le_bytes());
        b.extend(vec![0u8; (frames * block) as usize]);
        b
    }

    fn aiff(rate: u32, channels: u16, bits: u16, frames: u32) -> Vec<u8> {
        let mut comm = channels.to_be_bytes().to_vec();
        comm.extend(frames.to_be_bytes());
        comm.extend(bits.to_be_bytes());
        // 80-bit extended float of the rate
        let exp = 31 - rate.leading_zeros() as i32;
        let mant = (rate as u64) << (63 - exp);
        comm.extend(((16383 + exp) as u16).to_be_bytes());
        comm.extend(mant.to_be_bytes());
        let mut b = b"FORM".to_vec();
        b.extend((4 + 8 + comm.len() as u32).to_be_bytes());
        b.extend(b"AIFFCOMM");
        b.extend((comm.len() as u32).to_be_bytes());
        b.extend(comm);
        b
    }

    fn temp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("lg-aaf-test-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn names_and_ids_match_the_sdk() {
        assert_eq!(mangle("ContainerDefinitions", 0x2608, 22), "Containe-nitions-2608");
        assert_eq!(mangle("IdentificationList", 0x3b06, 22), "Identifi-ionList-3b06");
        assert_eq!(mangle("Segment", 0x4803, 32), "Segment-4803");
        assert_eq!(auid(ids::SOUND), [0x02, 0x02, 0x03, 0x01, 0x00, 0x02, 0x00, 0x00, 0x06, 0x0e, 0x2b, 0x34, 0x04, 0x01, 0x01, 0x01]);
        assert_eq!(code_of(&class(0x3b)), 0x3b);
        assert_eq!(civil(1_795_360_503), (2026, 11, 22, 15, 15, 3));
        assert_eq!(utf16("a"), vec![0x61, 0, 0, 0]);
        assert_eq!(from_utf16(&utf16("a one")), "a one");
    }

    #[test]
    fn urls_round_trip() {
        let p = Path::new("/m/My Song Audio/Keys #2 100%.wav");
        let u = path_url(p);
        assert_eq!(u, "file:///m/My%20Song%20Audio/Keys%20%232%20100%25.wav");
        assert_eq!(url_path(&u, Path::new("/x")), p);
        assert_eq!(url_path("file://localhost/a/b.wav", Path::new("/x")), Path::new("/a/b.wav"));
        assert_eq!(url_path("sub/c%20d.wav", Path::new("/base")), Path::new("/base/sub/c d.wav"));
        assert_eq!(url_path("file:///C:/Audio/a.wav", Path::new("/x")), Path::new("C:/Audio/a.wav"));
    }

    #[test]
    fn probes_wave_and_aiff_headers() {
        let w = wav(44_100, 2, 16, 100);
        let p = probe_bytes(&w, w.len() as u64).unwrap();
        assert_eq!((p.aiff, p.rate, p.channels, p.bits, p.frames), (false, 44_100, 2, 16, 100));
        assert_eq!(&p.summary[0..4], b"RIFF");
        assert_eq!(p.summary.len(), 12 + 8 + 16);
        let a = aiff(96_000, 1, 24, 250);
        let p = probe_bytes(&a, a.len() as u64).unwrap();
        assert_eq!((p.aiff, p.rate, p.channels, p.bits, p.frames), (true, 96_000, 1, 24, 250));
        assert_eq!(&p.summary[12..16], b"COMM");
    }

    #[test]
    fn round_trips_a_project() {
        let d = temp("round");
        let bass = d.join("Audio").join("Bass 1.wav");
        let keys = d.join("Audio").join("Keys.aif");
        std::fs::create_dir_all(bass.parent().unwrap()).unwrap();
        std::fs::write(&bass, wav(48_000, 2, 24, 480_000)).unwrap();
        std::fs::write(&keys, aiff(48_000, 1, 16, 240_000)).unwrap();
        let m = Model {
            name: "My Song".into(),
            edit_rate: 48_000,
            skipped: 0,
            tracks: vec![
                Track {
                    name: "Bass".into(),
                    clips: vec![Clip { file: bass.clone(), start: 0, offset: 0, length: 96_000, channels: 2 }, Clip { file: bass.clone(), start: 144_000, offset: 144_000, length: 48_000, channels: 2 }],
                    volume: vec![VolPoint { sample: 0, gain: 1.0 }, VolPoint { sample: 96_000, gain: 0.5 }, VolPoint { sample: 192_000, gain: 2.0 }],
                    pan: vec![VolPoint { sample: 0, gain: -0.5 }, VolPoint { sample: 96_000, gain: 0.25 }],
                },
                Track { name: "Keys".into(), clips: vec![Clip { file: keys.clone(), start: 24_000, offset: 12_000, length: 100_000, channels: 1 }], volume: vec![VolPoint { sample: 0, gain: 0.25 }], pan: vec![] },
                Track { name: "Empty".into(), clips: vec![], volume: vec![], pan: vec![] },
            ],
        };
        let out = d.join("My Song.aaf");
        write(&m, 48_000, &out).unwrap();
        // (LG_AAF_KEEP=<folder>: keeps the file and its audio for checking with other tools)
        if let Some(k) = std::env::var_os("LG_AAF_KEEP") {
            let k = PathBuf::from(k);
            let _ = std::fs::create_dir_all(k.join("Audio"));
            let _ = std::fs::copy(&out, k.join("My Song.aaf"));
            let _ = std::fs::copy(&bass, k.join("Audio").join("Bass 1.wav"));
            let _ = std::fs::copy(&keys, k.join("Audio").join("Keys.aif"));
        }
        let back = read(&out).unwrap();
        assert_eq!(back.name, "My Song");
        assert_eq!(back.edit_rate, 48_000);
        assert_eq!(back.skipped, 0);
        assert_eq!(back.tracks.len(), 2);
        assert_eq!(back.tracks[0].name, "Bass");
        assert_eq!(back.tracks[0].clips, m.tracks[0].clips);
        assert_eq!(back.tracks[1].clips, m.tracks[1].clips);
        assert_eq!(back.tracks[0].volume.len(), 3);
        for (a, b) in back.tracks[0].volume.iter().zip(&m.tracks[0].volume) {
            assert_eq!(a.sample, b.sample);
            assert!((a.gain - b.gain).abs() < 1e-4);
        }
        // pan around the gain: read back (-1 … 1)
        assert_eq!(back.tracks[0].pan.len(), 2);
        for (a, b) in back.tracks[0].pan.iter().zip(&m.tracks[0].pan) {
            assert_eq!(a.sample, b.sample);
            assert!((a.gain - b.gain).abs() < 1e-4, "{} {}", a.gain, b.gain);
        }
        assert!(back.tracks[1].pan.is_empty(), "centre: no pan group");
        // (a track at one volume reads back as one point at its start)
        assert_eq!(back.tracks[1].volume.len(), 1);
        assert!((back.tracks[1].volume[0].gain - 0.25).abs() < 1e-4);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn overlapping_clips_are_cut_and_unity_volume_has_no_gain_group() {
        let d = temp("overlap");
        let f = d.join("a.wav");
        std::fs::write(&f, wav(44_100, 2, 16, 44_100)).unwrap();
        let m = Model {
            name: "p".into(),
            edit_rate: 44_100,
            skipped: 0,
            tracks: vec![Track {
                name: "T".into(),
                clips: vec![Clip { file: f.clone(), start: 0, offset: 0, length: 20_000, channels: 2 }, Clip { file: f.clone(), start: 10_000, offset: 10_000, length: 20_000, channels: 2 }],
                volume: vec![VolPoint { sample: 0, gain: 1.0 }],
                pan: vec![],
            }],
        };
        let b = to_bytes(&m, 44_100).unwrap();
        let back = read_bytes(&b, &d).unwrap();
        assert_eq!(back.tracks[0].clips.len(), 2);
        assert_eq!((back.tracks[0].clips[1].start, back.tracks[0].clips[1].offset, back.tracks[0].clips[1].length), (20_000, 20_000, 10_000));
        assert!(back.tracks[0].volume.is_empty());
        let _ = std::fs::remove_dir_all(&d);
    }

    /// A file made by pyaaf2 (tests-data/pyaaf2.aaf; the script is not part of the repo): two
    /// tracks, the first with a gap and a source offset, volume as a varying value; the files are
    /// relative locators.
    #[test]
    fn reads_a_pyaaf2_file() {
        let b = include_bytes!("../tests-data/pyaaf2.aaf");
        let m = read_bytes(b, Path::new("/proj")).unwrap();
        assert_eq!(m.name, "Test Project");
        assert_eq!(m.edit_rate, 48_000);
        assert_eq!(m.tracks.len(), 2);
        assert_eq!(m.tracks[0].name, "Track 1");
        assert_eq!(m.tracks[0].clips.len(), 2);
        let c = &m.tracks[0].clips;
        assert_eq!((c[0].start, c[0].offset, c[0].length, c[0].channels), (0, 24_000, 24_000, 2));
        assert_eq!(c[0].file, Path::new("/proj/clip one.wav"));
        assert_eq!((c[1].start, c[1].offset, c[1].length, c[1].channels), (48_000, 0, 48_000, 1));
        assert_eq!(c[1].file, Path::new("/proj/clip b.wav"));
        let v = &m.tracks[0].volume;
        assert_eq!(v.len(), 2);
        assert_eq!((v[0].sample, v[1].sample), (0, 48_000));
        assert!((v[0].gain - 1.0).abs() < 1e-6 && (v[1].gain - 0.5).abs() < 1e-6);
        assert_eq!(m.tracks[1].clips.len(), 1);
        assert_eq!((m.tracks[1].clips[0].start, m.tracks[1].clips[0].offset, m.tracks[1].clips[0].length), (0, 10_000, 30_000));
        assert_eq!(m.tracks[1].volume.len(), 2);
        assert_eq!(m.skipped, 0);
    }
}
