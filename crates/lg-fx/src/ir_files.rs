//! Impulse response files for Space Designer (Space Convolver) ("Use impulse responses": any
//! mono or stereo AIFF or WAVE file, surround up to 7.1, discrete files and B-format):
//! - WAVE (PCM 8/16/24/32-bit, float 32/64, WAVE_FORMAT_EXTENSIBLE) and AIFF / AIFF-C (PCM
//!   big-endian, `sowt` little-endian, `fl32`) with any number of channels;
//! - multichannel files in the WAVE speaker order (4: L R Ls Rs; 6: L R C LFE Ls Rs; 7: + rear
//!   centre; 8: L R C LFE Ls Rs Lm Rm), mapped onto the bed by speaker;
//! - four channels on a stereo instance: a true stereo IR (left in to left out, left in to
//!   right out, right in to left out, right in to right out);
//! - discrete files: one mono file per speaker named `<name>_<speaker>` (`Hall_L.wav`,
//!   `Hall_C.wav`, `Hall_Ls.wav` …, Logic's channel labels), listed once under the `_L` file;
//! - B-format (first-order Ambisonics W X Y Z: a `.amb` file, or a WAVE_FORMAT_EXTENSIBLE file
//!   with the B-format sub-format), decoded for every speaker at its angle.

use lg_dsp::surround::{self as sr, Ch, Format};
use std::path::{Path, PathBuf};

/// How the channels of an IR are laid out.
#[derive(Clone, Debug, PartialEq)]
pub enum Layout {
    /// One or two channels (mono, stereo).
    Plain,
    /// Speaker channels (a multichannel file or a discrete set), in this order.
    Speakers(Vec<Ch>),
    /// First-order Ambisonics: W, X, Y, Z.
    BFormat,
    /// A four-channel file: true stereo on a stereo instance (LL, LR, RL, RR), quad (L R Ls Rs)
    /// on a surround one.
    FourChannel,
}

/// A loaded IR: one buffer per channel, the file's rate and the layout.
pub struct IrData {
    pub ch: Vec<Vec<f32>>,
    pub rate: f32,
    pub layout: Layout,
}

/// The WAVE / AIFF speaker order for a channel count (None: not a speaker layout).
pub fn file_order(n: usize) -> Option<Vec<Ch>> {
    use Ch::*;
    Some(match n {
        4 => vec![L, R, Ls, Rs],
        6 => vec![L, R, C, Lfe, Ls, Rs],
        7 => vec![L, R, C, Lfe, Ls, Rs, S],
        8 => vec![L, R, C, Lfe, Ls, Rs, Lm, Rm],
        _ => return None,
    })
}

const AMBI_GUID_TAIL: [u8; 12] = [0x21, 0x07, 0xd3, 0x11, 0x86, 0x44, 0xc8, 0xc1, 0xca, 0x00, 0x00, 0x00];

/// Reads every channel of a WAVE or AIFF file: (channels, rate, B-format sub-format seen).
pub fn read_channels(path: &Path) -> Option<(Vec<Vec<f32>>, f32, bool)> {
    let b = std::fs::read(path).ok()?;
    if b.len() >= 12 && &b[0..4] == b"RIFF" && &b[8..12] == b"WAVE" {
        return read_wave(&b);
    }
    if b.len() >= 12 && &b[0..4] == b"FORM" && (&b[8..12] == b"AIFF" || &b[8..12] == b"AIFC") {
        return read_aiff(&b).map(|(c, r)| (c, r, false));
    }
    None
}

fn read_wave(b: &[u8]) -> Option<(Vec<Vec<f32>>, f32, bool)> {
    let u16_at = |i: usize| u16::from_le_bytes([b[i], b[i + 1]]);
    let u32_at = |i: usize| u32::from_le_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]]);
    let mut at = 12;
    let (mut fmt, mut ch, mut rate, mut bits, mut ambi) = (0u16, 0usize, 0u32, 0u16, false);
    while at + 8 <= b.len() {
        let id = &b[at..at + 4];
        let len = u32_at(at + 4) as usize;
        let body = at + 8;
        if id == b"fmt " && body + 16 <= b.len() {
            fmt = u16_at(body);
            ch = u16_at(body + 2) as usize;
            rate = u32_at(body + 4);
            bits = u16_at(body + 14);
            if fmt == 0xfffe && body + 40 <= b.len() {
                fmt = u16_at(body + 24);
                ambi = b[body + 28..body + 40] == AMBI_GUID_TAIL;
            }
        } else if id == b"data" && ch > 0 && bits >= 8 {
            let data = &b[body..(body + len).min(b.len())];
            let bps = (bits / 8) as usize;
            let frames = data.len() / (bps * ch);
            let sample = |k: usize| -> f32 {
                let s = &data[k * bps..k * bps + bps];
                match (fmt, bits) {
                    (1, 8) => (s[0] as f32 - 128.0) / 128.0,
                    (1, 16) => i16::from_le_bytes([s[0], s[1]]) as f32 / 32768.0,
                    (1, 24) => ((i32::from_le_bytes([0, s[0], s[1], s[2]])) >> 8) as f32 / 8_388_608.0,
                    (1, 32) => i32::from_le_bytes([s[0], s[1], s[2], s[3]]) as f32 / 2_147_483_648.0,
                    (3, 32) => f32::from_le_bytes([s[0], s[1], s[2], s[3]]),
                    (3, 64) => f64::from_le_bytes([s[0], s[1], s[2], s[3], s[4], s[5], s[6], s[7]]) as f32,
                    _ => 0.0,
                }
            };
            let chans = (0..ch).map(|c| (0..frames).map(|f| sample(f * ch + c)).collect()).collect();
            return Some((chans, rate as f32, ambi));
        }
        at = body + len + (len & 1);
    }
    None
}

/// An 80-bit IEEE extended float (AIFF's sample rate).
fn ext80(x: &[u8]) -> f64 {
    let exp = (((x[0] as i32) & 0x7f) << 8 | x[1] as i32) - 16383 - 63;
    let mant = u64::from_be_bytes([x[2], x[3], x[4], x[5], x[6], x[7], x[8], x[9]]);
    let v = mant as f64 * 2f64.powi(exp);
    if x[0] & 0x80 != 0 { -v } else { v }
}

fn read_aiff(b: &[u8]) -> Option<(Vec<Vec<f32>>, f32)> {
    let u32_at = |i: usize| u32::from_be_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]]);
    let mut at = 12;
    let (mut ch, mut bits, mut rate, mut comp) = (0usize, 0usize, 0f64, *b"NONE");
    while at + 8 <= b.len() {
        let id = &b[at..at + 4];
        let len = u32_at(at + 4) as usize;
        let body = at + 8;
        if id == b"COMM" && body + 18 <= b.len() {
            ch = u16::from_be_bytes([b[body], b[body + 1]]) as usize;
            bits = u16::from_be_bytes([b[body + 6], b[body + 7]]) as usize;
            rate = ext80(&b[body + 8..body + 18]);
            if len >= 22 && body + 22 <= b.len() {
                comp.copy_from_slice(&b[body + 18..body + 22]);
            }
        } else if id == b"SSND" && ch > 0 && bits > 0 && body + 8 <= b.len() {
            let off = u32_at(body) as usize;
            let start = (body + 8 + off).min(b.len());
            let data = &b[start..(body + len).min(b.len())];
            let float = &comp == b"fl32" || &comp == b"FL32";
            let le = &comp == b"sowt";
            let bps = if float { 4 } else { bits.div_ceil(8) };
            let frames = data.len() / (bps * ch);
            let sample = |k: usize| -> f32 {
                let s = &data[k * bps..k * bps + bps];
                if float {
                    return f32::from_be_bytes([s[0], s[1], s[2], s[3]]);
                }
                let mut v: i64 = 0;
                for j in 0..bps {
                    let byte = if le { s[bps - 1 - j] } else { s[j] };
                    v = (v << 8) | byte as i64;
                }
                let full = bps * 8;
                let v = (v << (64 - full)) >> (64 - full);
                v as f32 / (1i64 << (full - 1)) as f32
            };
            let chans = (0..ch).map(|c| (0..frames).map(|f| sample(f * ch + c)).collect()).collect();
            return Some((chans, rate as f32));
        }
        at = body + len + (len & 1);
    }
    None
}

/// The file types an IR can be.
pub fn is_ir_file(p: &Path) -> bool {
    p.extension().and_then(|x| x.to_str()).is_some_and(|x| matches!(x.to_ascii_lowercase().as_str(), "wav" | "wave" | "aif" | "aiff" | "aifc" | "amb"))
}

/// A discrete file's base name and speaker (`Hall_Ls.wav` -> ("Hall", Ls)).
pub fn discrete_part(p: &Path) -> Option<(String, Ch)> {
    let stem = p.file_stem()?.to_str()?;
    let (base, tail) = stem.rsplit_once('_')?;
    let c = Ch::ALL.into_iter().find(|c| c.label().eq_ignore_ascii_case(tail) && (c.label() == tail || tail.len() > 1))?;
    Some((base.to_string(), c))
}

/// The other files of the discrete set `p` belongs to (with `p`), by speaker; None unless at
/// least the left and right files are there.
pub fn discrete_set(p: &Path) -> Option<Vec<(Ch, PathBuf)>> {
    let (base, _) = discrete_part(p)?;
    let dir = p.parent()?;
    let ext = p.extension()?.to_str()?.to_ascii_lowercase();
    let mut v: Vec<(Ch, PathBuf)> = std::fs::read_dir(dir)
        .ok()?
        .flatten()
        .map(|e| e.path())
        .filter(|q| q.extension().and_then(|x| x.to_str()).is_some_and(|x| x.eq_ignore_ascii_case(&ext)))
        .filter_map(|q| discrete_part(&q).filter(|(b, _)| *b == base).map(|(_, c)| (c, q)))
        .collect();
    v.sort_by_key(|(c, _)| Ch::ALL.iter().position(|x| x == c));
    v.dedup_by_key(|(c, _)| *c);
    (v.len() >= 2 && v.iter().any(|(c, _)| *c == Ch::L) && v.iter().any(|(c, _)| *c == Ch::R)).then_some(v)
}

/// The list entries of a folder's IRs: a discrete set shows once (its `_L` file).
pub fn listed(p: &Path) -> bool {
    match discrete_part(p) {
        Some((_, c)) if c != Ch::L => discrete_set(p).is_none(),
        _ => true,
    }
}

/// Loads an IR entry (a file, or a discrete set by its `_L` file).
pub fn load(path: &Path) -> Option<IrData> {
    if discrete_part(path).is_some_and(|(_, c)| c == Ch::L)
        && let Some(set) = discrete_set(path)
    {
        let mut ch = Vec::new();
        let mut order = Vec::new();
        let mut rate = 0.0;
        for (c, p) in set {
            let (mut x, r, _) = read_channels(&p)?;
            rate = r;
            ch.push(x.swap_remove(0));
            order.push(c);
        }
        return Some(IrData { ch, rate, layout: Layout::Speakers(order) });
    }
    let (ch, rate, ambi) = read_channels(path)?;
    let amb = ambi || path.extension().is_some_and(|x| x.eq_ignore_ascii_case("amb"));
    let layout = match ch.len() {
        1 | 2 => Layout::Plain,
        4 if amb => Layout::BFormat,
        4 => Layout::FourChannel,
        n => file_order(n).map_or(Layout::Plain, Layout::Speakers),
    };
    Some(IrData { ch, rate, layout })
}

/// The IR Format display's text for an IR entry.
pub fn format_name(path: &Path) -> &'static str {
    if discrete_part(path).is_some_and(|(_, c)| c == Ch::L)
        && let Some(set) = discrete_set(path)
    {
        return name_for(set.len(), false);
    }
    let amb = path.extension().is_some_and(|x| x.eq_ignore_ascii_case("amb"));
    match read_channels(path) {
        Some((c, _, ambi)) => name_for(c.len(), ambi || amb),
        None => "",
    }
}

fn name_for(n: usize, ambi: bool) -> &'static str {
    match (n, ambi) {
        (4, true) => "B-Format",
        (1, _) => "Mono",
        (2, _) => "Stereo",
        (4, _) => "Quad",
        (6, _) => "5.1",
        (7, _) => "6.1",
        (8, _) => "7.1",
        _ => "Multichannel",
    }
}

/// The impulse response one speaker of a bed gets from an IR (by the bed's channel `c` in
/// format `bed`): its own channel when the IR has that speaker, a B-format IR decoded at the
/// speaker's angle, else the left or right channel by the speaker's side. Each IR's channels
/// are `src` (already shaped).
pub fn for_speaker(src: &[Vec<f32>], layout: &Layout, bed: Option<Format>, c: Ch) -> Vec<f32> {
    let quad;
    let layout = if *layout == Layout::FourChannel {
        quad = Layout::Speakers(file_order(4).unwrap_or_default());
        &quad
    } else {
        layout
    };
    let side = |left: bool| -> Vec<f32> {
        match layout {
            Layout::Speakers(o) => o.iter().position(|x| *x == if left { Ch::L } else { Ch::R }).and_then(|i| src.get(i)).cloned().unwrap_or_default(),
            Layout::BFormat => decode(src, if left { -30.0 } else { 30.0 }),
            _ => src.get(usize::from(!left).min(src.len().saturating_sub(1))).cloned().unwrap_or_default(),
        }
    };
    let left = matches!(c, Ch::L | Ch::Lc | Ch::Lm | Ch::Ls | Ch::Lt | Ch::Lts | Ch::Ltm);
    match layout {
        Layout::Speakers(o) => match o.iter().position(|x| *x == c) {
            Some(i) => src[i].clone(),
            None => side(left),
        },
        Layout::BFormat => {
            let az = bed.map_or(if left { -30.0 } else { 30.0 }, |f| sr::position(f, c).0);
            decode(src, az)
        }
        _ => side(left),
    }
}

/// A first-order B-format decode (W at -3 dB, FuMa) towards azimuth `az` degrees (0 front, +
/// right; X front, Y left).
pub fn decode(src: &[Vec<f32>], az: f32) -> Vec<f32> {
    let n = src.first().map_or(0, |c| c.len());
    let a = az.to_radians();
    let (gx, gy) = (a.cos(), -a.sin());
    (0..n)
        .map(|i| {
            let w = src[0][i] * std::f32::consts::SQRT_2;
            let x = src.get(1).map_or(0.0, |c| c[i]);
            let y = src.get(2).map_or(0.0, |c| c[i]);
            0.5 * (w + x * gx + y * gy)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wav(path: &Path, chans: &[Vec<f32>]) {
        let (n, k) = (chans[0].len(), chans.len());
        let mut b = Vec::new();
        b.extend(b"RIFF");
        b.extend(((36 + n * k * 2) as u32).to_le_bytes());
        b.extend(b"WAVEfmt ");
        b.extend(16u32.to_le_bytes());
        b.extend(1u16.to_le_bytes());
        b.extend((k as u16).to_le_bytes());
        b.extend(48000u32.to_le_bytes());
        b.extend((48000 * 2 * k as u32).to_le_bytes());
        b.extend((2 * k as u16).to_le_bytes());
        b.extend(16u16.to_le_bytes());
        b.extend(b"data");
        b.extend(((n * k * 2) as u32).to_le_bytes());
        for i in 0..n {
            for c in chans {
                b.extend(((c[i] * 32767.0) as i16).to_le_bytes());
            }
        }
        std::fs::write(path, b).unwrap();
    }

    fn aiff(path: &Path, x: &[f32]) {
        let mut b = Vec::new();
        let ssnd = 8 + x.len() * 2;
        b.extend(b"FORM");
        b.extend(((4 + 26 + 8 + ssnd) as u32).to_be_bytes());
        b.extend(b"AIFFCOMM");
        b.extend(18u32.to_be_bytes());
        b.extend(1u16.to_be_bytes());
        b.extend((x.len() as u32).to_be_bytes());
        b.extend(16u16.to_be_bytes());
        // 44100 as 80-bit extended
        b.extend([0x40, 0x0e, 0xac, 0x44, 0, 0, 0, 0, 0, 0]);
        b.extend(b"SSND");
        b.extend((ssnd as u32).to_be_bytes());
        b.extend([0u8; 8]);
        for v in x {
            b.extend(((v * 32767.0) as i16).to_be_bytes());
        }
        std::fs::write(path, b).unwrap();
    }

    fn dir(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("lgfx-irf-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn aiff_files_load_with_their_rate() {
        let d = dir("aiff");
        let f = d.join("room.aif");
        aiff(&f, &[0.5, -0.25, 0.0]);
        let ir = load(&f).unwrap();
        assert_eq!(ir.rate, 44100.0);
        assert!((ir.ch[0][0] - 0.5).abs() < 1e-3 && (ir.ch[0][1] + 0.25).abs() < 1e-3);
        assert_eq!(format_name(&f), "Mono");
        assert!(is_ir_file(&f));
    }

    #[test]
    fn a_six_channel_file_is_5_1_in_wave_order() {
        let d = dir("51");
        let f = d.join("hall.wav");
        let chans: Vec<Vec<f32>> = (0..6).map(|k| vec![k as f32 * 0.1; 4]).collect();
        wav(&f, &chans);
        let ir = load(&f).unwrap();
        assert_eq!(format_name(&f), "5.1");
        assert_eq!(ir.layout, Layout::Speakers(file_order(6).unwrap()));
        // the bed's centre gets the file's third channel, its Ls the fifth
        let c = for_speaker(&ir.ch, &ir.layout, Some(Format::S51), Ch::C);
        assert!((c[0] - 0.2).abs() < 1e-3);
        let ls = for_speaker(&ir.ch, &ir.layout, Some(Format::S51), Ch::Ls);
        assert!((ls[0] - 0.4).abs() < 1e-3);
    }

    #[test]
    fn discrete_files_load_as_one_ir_listed_once() {
        let d = dir("disc");
        for (k, c) in ["L", "R", "C", "Ls", "Rs"].iter().enumerate() {
            wav(&d.join(format!("Hall_{c}.wav")), &[vec![k as f32 * 0.1 + 0.05; 4]]);
        }
        let l = d.join("Hall_L.wav");
        assert!(listed(&l) && !listed(&d.join("Hall_Ls.wav")));
        let ir = load(&l).unwrap();
        assert_eq!(ir.ch.len(), 5);
        let ls = for_speaker(&ir.ch, &ir.layout, Some(Format::S51), Ch::Ls);
        assert!((ls[0] - 0.35).abs() < 1e-3, "{ls:?}");
        assert_eq!(format_name(&l), "Multichannel");
        // a file that only looks like a part stays an IR of its own
        wav(&d.join("Room_C.wav"), &[vec![0.1; 4]]);
        assert!(listed(&d.join("Room_C.wav")));
    }

    #[test]
    fn b_format_decodes_towards_each_speaker() {
        let d = dir("amb");
        let f = d.join("church.amb");
        // a source straight ahead: W = 1/sqrt2, X = 1, Y = 0
        wav(&f, &[vec![0.7071; 2], vec![1.0 * 0.99; 2], vec![0.0; 2], vec![0.0; 2]]);
        let ir = load(&f).unwrap();
        assert_eq!(ir.layout, Layout::BFormat);
        assert_eq!(format_name(&f), "B-Format");
        let front = for_speaker(&ir.ch, &ir.layout, Some(Format::S51), Ch::C)[0];
        let back = for_speaker(&ir.ch, &ir.layout, Some(Format::S51), Ch::Ls)[0];
        // (a first-order cardioid: about a third at 110 degrees)
        assert!(front > 0.9 && back.abs() < 0.4 && front > 2.5 * back.abs(), "{front} {back}");
    }
}
