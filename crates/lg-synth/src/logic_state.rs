//! Logic's saved state of the sampler family, beside the Studio instrument that stands in for it
//! (R10 byte diffs, plugins/state-R10/DECODED.md). These plug-ins have no GAMETSPP float block
//! (see lg-dsp logicmap), their AuCU state is
//!  - Sampler, Quick Sampler, Drum Kit Designer: a sparse list of controls by Logic id, each
//!    stored once changed (Sampler: a byte id list at 520 and an int16 value block at 620; Quick
//!    Sampler and Drum Kit Designer: (int32 id, int32 value) pairs from 260, the count at 180);
//!  - Sample Alchemy, Alchemy: an embedded plain-text preset ("Key = value" lines).
//! `state` here is the chunk's payload (the project's AuCU chunk without its 36-byte header).
//! As with the float maps, the state is kept as loaded: a save patches only the controls whose
//! Studio value was changed since the load, everything else stays byte for byte.

use lg_dsp::logicmap::Conv;

pub const HEADER: usize = 36;

const SAMPLER_LIST: usize = 556 - HEADER;
const SAMPLER_LIST_END: usize = 656 - HEADER;
const SAMPLER_VALS: usize = 656 - HEADER;
/// The value block ends here (the last two bytes absorb an inserted value).
const SAMPLER_VALS_END: usize = 750 - HEADER;
/// Sampler values at list index 0..=10 are all int16 in list order.
const SAMPLER_I16_SLOTS: usize = 11;
const PAIR_COUNT: usize = 216 - HEADER;
const PAIRS: usize = 296 - HEADER;
/// A new control goes in just before this one (Glide): where Logic put Coarse/Fine/Transpose/Mono.
const ANCHOR: u32 = 0x14;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Sampler,
    Quick,
    DrumKit,
    SampleAlchemy,
    Alchemy,
}

#[derive(Clone, Copy, Debug)]
pub enum Loc {
    /// Sampler: its id in the byte list (int16 value). Quick Sampler / Drum Kit Designer: the pair's id (int32 value). Absent: the control is at Logic's default (0).
    Id(u32),
    /// The text preset's `key = number` line; the first occurrence, or all of them (the performance Controls, repeated per section).
    Text(&'static str, bool),
    /// The text preset's n-th `key = number` line (source A–D, LFO n, AHDSR n…); `true`: only
    /// read while the line carries no modulation (a modulated base value isn't what sounds:
    /// the stand-in keeps its own, which follows Logic's default sound).
    Nth(&'static str, u8, bool),
    /// Quick Sampler: a (u16 id, i16 value) pair in the embedded parameter chunk's tail.
    Pair16(u32),
    /// Quick Sampler: a frame number of a zone record of the embedded instrument (by the zone's
    /// name; the byte offset in the zone's data), as a fraction of the sample's length.
    Rec(&'static str, u16),
    /// Quick Sampler: bit 0 of a byte of a zone record's data (the Classic zone's loop switch).
    RecFlag(&'static str, u16),
}

/// One control: the Studio parameter, where Logic keeps it, the conversion (Logic's number -> Studio).
#[derive(Clone, Copy, Debug)]
pub struct Tie {
    pub id: u32,
    pub loc: Loc,
    pub conv: Conv,
}

const fn t(id: u32, loc: Loc, conv: Conv) -> Tie {
    Tie { id, loc, conv }
}

fn db60_in(x: f64) -> f64 {
    if x <= 1e-6 {
        -120.0
    } else {
        60.0 * x.log10()
    }
}
fn db60_out(db: f64) -> f64 {
    10f64.powf(db / 60.0)
}

use Conv::{Lin, Same};
use Loc::{Id, Nth, Pair16, Rec, RecFlag, Text};

fn cut_in(x: f64) -> f64 {
    20.0 * 1000f64.powf((x / 1000.0).clamp(0.0, 1.0))
}
fn cut_out(hz: f64) -> f64 {
    ((hz.max(20.0) / 20.0).ln() / 1000f64.ln() * 1000.0).clamp(0.0, 1000.0)
}

/// Sampler: Output Volume (dB), Pitch Bend Up, Polyphony, Fine Tune (cent), Transpose, Filter 1
/// Cutoff (per mille of the knob -> Hz on the Sampler's 20 Hz-20 kHz sweep).
/// R11 adds Filter 1 on, Glide (raw 0..127 -> seconds, a curve fitted to three samples) and Env 1 Amp's
/// attack (stored twice, ids 82 and 83), decay and release (raw 0..127 -> 10 s x (raw/127)^4).
pub static SAMPLER: &[Tie] = &[
    t(0, Id(7), Same),
    t(12, Id(3), Same),
    t(13, Id(5), Same),
    t(11, Id(0x0f), Same),
    t(10, Id(0x2d), Same),
    t(6, Id(0x1e), Conv::Fn(cut_in, cut_out)),
    t(5, Id(44), Same),
    t(crate::sampler_synth::GLIDE, Id(0x14), Conv::Fn(glide_in, glide_out)),
    t(crate::sampler_synth::ENV1 + 2, Id(82), Conv::Fn(env_in, env_out)),
    t(crate::sampler_synth::ENV1 + 2, Id(83), Conv::Fn(env_in, env_out)),
    t(crate::sampler_synth::ENV1 + 5, Id(84), Conv::Fn(env_in, env_out)),
    t(crate::sampler_synth::ENV1 + 7, Id(85), Conv::Fn(env_in, env_out)),
];

/// Env 1 Amp time: raw 0..127 -> seconds (R11: 34 = 51 ms, 60 = 498 ms, 85 = 2007 ms).
fn env_in(x: f64) -> f64 {
    10.0 * (x.clamp(0.0, 127.0) / 127.0).powi(4)
}
fn env_out(s: f64) -> f64 {
    127.0 * (s.max(0.0) / 10.0).powf(0.25)
}
/// Glide: raw -> seconds, log-linear between R11's samples (13 = 51 ms, 70 = 502 ms, 112 = 2021 ms), 0 = off.
const GLIDE_PTS: [(f64, f64); 4] = [(0.0, 0.0), (13.0, 0.051), (70.0, 0.502), (112.0, 2.021)];
fn glide_in(x: f64) -> f64 {
    let x = x.clamp(0.0, 127.0);
    if x <= 13.0 {
        return 0.051 * x / 13.0;
    }
    let (a, b) = if x <= 70.0 { (GLIDE_PTS[1], GLIDE_PTS[2]) } else { (GLIDE_PTS[2], GLIDE_PTS[3]) };
    (a.1.ln() + (b.1.ln() - a.1.ln()) * (x - a.0) / (b.0 - a.0)).exp().min(5.0)
}
fn glide_out(sec: f64) -> f64 {
    if sec <= 0.051 {
        return 13.0 * sec.max(0.0) / 0.051;
    }
    let (a, b) = if sec <= 0.502 { (GLIDE_PTS[1], GLIDE_PTS[2]) } else { (GLIDE_PTS[2], GLIDE_PTS[3]) };
    (a.0 + (b.0 - a.0) * (sec.ln() - a.1.ln()) / (b.1.ln() - a.1.ln())).clamp(0.0, 127.0)
}
/// Quick Sampler: Amp Volume (dB), Coarse, Fine, Filter Resonance (per mille).
/// R11: Mode (0 Classic, 1 One Shot, 2 Slice), Loop mode (0 No Loop, 1 Forward) and the Classic zone's
/// sample start / end / loop start / loop end markers.
pub static QUICK: &[Tie] = &[
    t(13, Id(7), Same),
    t(1000, Id(0x0e), Same),
    t(1001, Id(0x0f), Same),
    t(12, Id(29), Lin(0.001, 0.0)),
    t(crate::quick::MODE, Pair16(0x12c), Same),
    t(crate::quick::LOOP_MODE, Pair16(0x132), Same),
    t(crate::quick::LOOP_MODE, RecFlag("Classic Zone", 33), Same),
    t(crate::quick::START, Rec("Classic Zone", 12), Same),
    t(crate::quick::END, Rec("Classic Zone", 16), Same),
    t(crate::quick::LOOP_START, Rec("Classic Zone", 20), Same),
    t(crate::quick::LOOP_END, Rec("Classic Zone", 24), Same),
];
/// Drum Kit Designer: Input Mapping, then Tune (cent -> semitones) and Gain (dB) of Kick, Snare, Hi-Hat, Ride.
pub static DRUM_KIT: &[Tie] = &[
    t(400, Id(2), Same),
    // Tune (cent -> semitones) and Gain (dB) of Kick, Snare, Hi-Hat, Ride, then Toms (Studio's three toms) and Crash (its two crashes)
    t(410, Id(4), Lin(0.01, 0.0)),
    t(430, Id(6), Same),
    t(411, Id(11), Lin(0.01, 0.0)),
    t(431, Id(13), Same),
    t(415, Id(18), Lin(0.01, 0.0)),
    t(435, Id(20), Same),
    t(418, Id(25), Lin(0.01, 0.0)),
    t(438, Id(27), Same),
    t(412, Id(32), Lin(0.01, 0.0)),
    t(413, Id(32), Lin(0.01, 0.0)),
    t(414, Id(32), Lin(0.01, 0.0)),
    t(432, Id(34), Same),
    t(433, Id(34), Same),
    t(434, Id(34), Same),
    t(416, Id(39), Lin(0.01, 0.0)),
    t(417, Id(39), Lin(0.01, 0.0)),
    t(436, Id(41), Same),
    t(437, Id(41), Same),
    // Dampen (0..100 %, ids 52..57 for Kick, Snare, Hi-Hat, Ride, Toms, Crash) -> Studio's decay ratio 1 .. 0.2
    t(420, Id(52), Lin(-0.008, 1.0)),
    t(421, Id(53), Lin(-0.008, 1.0)),
    t(425, Id(54), Lin(-0.008, 1.0)),
    t(428, Id(55), Lin(-0.008, 1.0)),
    t(422, Id(56), Lin(-0.008, 1.0)),
    t(423, Id(56), Lin(-0.008, 1.0)),
    t(424, Id(56), Lin(-0.008, 1.0)),
    t(426, Id(57), Lin(-0.008, 1.0)),
    t(427, Id(57), Lin(-0.008, 1.0)),
];

pub fn ties(kind: Kind) -> &'static [Tie] {
    match kind {
        Kind::Sampler => SAMPLER,
        Kind::Quick => QUICK,
        Kind::DrumKit => DRUM_KIT,
        Kind::SampleAlchemy => {
            static T: std::sync::OnceLock<Vec<Tie>> = std::sync::OnceLock::new();
            T.get_or_init(sample_alchemy_ties)
        }
        Kind::Alchemy => {
            static T: std::sync::OnceLock<Vec<Tie>> = std::sync::OnceLock::new();
            T.get_or_init(alchemy_ties)
        }
    }
}

fn leak(x: String) -> &'static str {
    Box::leak(x.into_boxed_str())
}

fn time20_in(x: f64) -> f64 {
    20.0 * x.clamp(0.0, 1.0).powf(5.75)
}
fn time20_out(s: f64) -> f64 {
    (s.max(0.0) / 20.0).powf(1.0 / 5.75)
}
fn hz_in(x: f64) -> f64 {
    0.02 * 11000f64.powf(x.clamp(0.0, 1.0))
}
fn hz_out(h: f64) -> f64 {
    (h.max(0.02) / 0.02).ln() / 11000f64.ln()
}

/// The source keys of the text preset (per source A–D, its n-th line) shared by Alchemy and
/// Sample Alchemy: (key, read only unmodulated, Logic -> Studio).
const PAN: Conv = Lin(2.0, -1.0);
const COARSE: Conv = Lin(72.0, -36.0);
const FINE: Conv = Lin(200.0, -100.0);

/// Alchemy's text preset -> Alchemist (ids: alchemy_params, alchemy_arp, the source filter block).
fn alchemy_ties() -> Vec<Tie> {
    use crate::alchemy_arp as arp;
    let mut v = Vec::new();
    let mut n = |id: u32, k: &'static str, i: u8, plain: bool, c: Conv| v.push(t(id, Nth(k, i, plain), c));
    for s in 0..4u8 {
        let u = s as u32;
        n(277 + u, "SOn", s, false, Same);
        n(19 + u, "SAmp", s, false, Same);
        n(23 + u, "SPan", s, true, PAN);
        n(27 + u, "STunCrs", s, true, COARSE);
        n(31 + u, "STunFin", s, false, FINE);
        n(35 + u, "SPos", s, true, Same);
        n(293 + u, "SAdOn", s, false, Same);
        n(297 + u, "SVAOn", s, false, Same);
        n(305 + u, "SNsOn", s, false, Same);
        n(309 + u, "SSpOn", s, false, Same);
        n(313 + u, "SGrOn", s, false, Same);
        n(204 + u, "SVAVol", s, true, Same);
        n(208 + u, "SVASym", s, true, Same);
        n(212 + u, "SVAPhas", s, true, Same);
        n(216 + u, "SVAUnis", s, true, Same);
        n(220 + u, "SVANOsc", s, true, Lin(7.0, 1.0));
        n(250 + u, "SVASync", s, true, Same);
        n(47 + u, "SGrDens", s, true, Same);
        for (k, (cut, res)) in [("SF1Cut", "SF1Res"), ("SF2Cut", "SF2Res"), ("SF3Cut", "SF3Res")].into_iter().enumerate() {
            n(51 + 8 * k as u32 + u, cut, s, true, Same);
            n(55 + 8 * k as u32 + u, res, s, true, Same);
        }
        let b = crate::alchemy::SRC_FILT + 16 * u;
        for k in 0..3u32 {
            n(b + k, leak(format!("SF{}On", k + 1)), s, false, Same);
            n(b + 5 + k, leak(format!("SF{}Drv", k + 1)), s, true, Same);
        }
        n(b + 8, "SFiPar", s, false, Same);
        n(crate::alchemy::WAIT + u, "SWait", s, true, Lin(2.0, 0.0));
    }
    // main filters
    for (id, k) in [(364, "F1On"), (366, "F1Fat"), (367, "F2On"), (369, "F2Fat")] {
        n(id, k, 0, false, Same);
    }
    for (id, k) in [(85, "F1Cut"), (86, "F1Res"), (87, "F1Drive"), (88, "F1FxMix"), (89, "F2Cut"), (90, "F2Res"), (91, "F2Drive"), (92, "F2FxMix"), (93, "FSerMix")] {
        n(id, k, 0, true, Same);
    }
    // master
    n(94, "Amp", 0, true, Same);
    n(95, "Pan", 0, true, PAN);
    n(96, "TuneCrs", 0, true, COARSE);
    n(97, "TuneFine", 0, true, FINE);
    n(98, "Porto", 0, true, Lin(2.0, 0.0));
    n(99, "Volume", 0, true, Conv::Fn(db60_in, db60_out));
    n(376, "NmVoices", 0, false, Same);
    n(391, "PbUp", 0, false, Same);
    n(396, "PbDown", 0, false, Lin(-1.0, 0.0));
    // AHDSR 1-2, LFO 1-7 (times and rates on Alchemy's 0..1 knob curves)
    for e in 0..2u8 {
        let u = e as u32;
        n(128 + u, "AhdAttck", e, true, Conv::Fn(time20_in, time20_out));
        n(130 + u, "AhdHold", e, true, Conv::Fn(time20_in, time20_out));
        n(132 + u, "AhdDecay", e, true, Conv::Fn(time20_in, time20_out));
        n(134 + u, "AhdSustn", e, true, Same);
        n(136 + u, "AhdRelse", e, true, Conv::Fn(time20_in, time20_out));
    }
    for l in 0..7u8 {
        let u = l as u32;
        n(100 + u, "LfoRate", l, true, Conv::Fn(hz_in, hz_out));
        n(107 + u, "LfoDelay", l, true, Conv::Fn(time20_in, time20_out));
        n(114 + u, "LfoAttck", l, true, Conv::Fn(time20_in, time20_out));
        n(121 + u, "LfoPhase", l, true, Same);
    }
    // arpeggiator (the main one: the first <arp> lines) and its first pattern's length
    n(arp::MODE, "ArpMode", 0, true, Lin(7.0, 0.0));
    n(arp::RATE, "ArpRate", 0, true, Lin((arp::RATES.len() - 1) as f64, 0.0));
    n(arp::SYNC, "ArpSync", 0, false, Same);
    n(arp::OCTAVE, "ArpOct", 0, true, Lin(3.0, 1.0));
    n(arp::LENGTH, "ArpSustn", 0, true, Same);
    n(arp::SWING, "ArpShuff", 0, true, Same);
    n(arp::NOTE_VEL, "ArpKVel", 0, true, Same);
    n(arp::SPLIT, "ArpSplit", 0, true, Lin(127.0, 0.0));
    n(arp::LATCH, "ArpLatch", 0, true, Lin(2.0, 0.0));
    n(arp::pat(0, 0), "arpNumSteps", 0, false, Same);
    // the performance Controls, X/Y pads and envelope knobs (every snapshot copy written)
    let perform = ["_Contrl1", "_Contrl2", "_Contrl3", "_Contrl4", "_Contrl5", "_Contrl6", "_Contrl7", "_Contrl8", "_XyPad1x", "_XyPad1y", "_XyPad2x", "_XyPad2y", "_EnvAtt", "_EnvDec", "_EnvSust", "_EnvRel"];
    for (k, key) in perform.into_iter().enumerate() {
        v.push(t(crate::alchemy::PERFORM_IDS[k], Text(key, true), Same));
    }
    v
}

/// Sample Alchemy's text preset -> Studio's Sample Alchemy (sample_alchemy ids).
fn sample_alchemy_ties() -> Vec<Tie> {
    use crate::sample_alchemy::{self as sa, o, sid};
    let mut v = vec![t(sa::VOLUME, Text("Volume", false), Conv::Fn(db60_in, db60_out))];
    let mut n = |id: u32, k: &'static str, i: u8, plain: bool, c: Conv| v.push(t(id, Nth(k, i, plain), c));
    for s in 0..4u8 {
        let x = s as usize;
        n(sid(x, o::VOL), "SAmp", s, false, Same);
        n(sid(x, o::FINE), "STunFin", s, false, FINE);
        n(sid(x, o::ON), "SOn", s, false, Same);
        n(sid(x, o::PAN), "SPan", s, true, PAN);
        n(sid(x, o::COARSE), "STunCrs", s, true, COARSE);
        n(sid(x, o::F_ON), "SF1On", s, false, Same);
        n(sid(x, o::F_CUT), "SF1Cut", s, true, Same);
        n(sid(x, o::F_RES), "SF1Res", s, true, Same);
        n(sid(x, o::MODE), leak(format!("QAS{}SynthMode", s + 1)), 0, false, Same);
        n(sid(x, o::LOOP_END), leak(format!("QAS{}LoopEnd", s + 1)), 0, false, Same);
        n(sid(x, o::SPEED_SYNC), leak(format!("QAS{}SpeedSync", s + 1)), 0, false, Same);
    }
    n(sa::POLY, "NmVoices", 0, false, Same);
    n(sa::BEND_UP, "PbUp", 0, false, Same);
    n(sa::BEND_DOWN, "PbDown", 0, false, Lin(-1.0, 0.0));
    n(sa::GLIDE, "Porto", 0, true, Lin(5.0, 0.0));
    n(sa::PLAY_MODE, "QAPlayMode", 0, false, Same);
    n(sa::GLOBAL_FILTER, "QAFilterGlobalMode", 0, false, Same);
    n(sa::PREVIEW, "QAPreview", 0, false, Same);
    n(sa::PREVIEW_KEY, "QASamplePreviewRootKey", 0, false, Same);
    n(sa::SAMPLE_LOCK, "QASampleLock", 0, false, Same);
    n(sa::MIXER_SHOW, "QAShowMixer", 0, false, Same);
    n(sa::MATRIX_SHOW, "QAShowModMatrix", 0, false, Same);
    v
}

// ---- the embedded EXS instrument (Sampler once a zone is edited, Quick Sampler once audio is loaded) ----

/// One chunk of the instrument Logic embeds in the state: 84 bytes of header (type word, size, 'TBOS' at +16,
/// the 64-byte name at +20), then `size` bytes of data. Kind 0 instrument, 1 zone, 2 group, 3 sample, 4 parameters.
#[derive(Clone, Debug)]
pub struct ExsChunk {
    pub o: usize,
    pub kind: u32,
    pub name: String,
    pub data: usize,
    pub size: usize,
}

pub fn exs_chunks(b: &[u8]) -> Vec<ExsChunk> {
    let mut v = Vec::new();
    let Some(start) = (HEADER..b.len().saturating_sub(4)).find(|&i| &b[i..i + 4] == b"TBOS") else { return v };
    let mut o = start - 16;
    while o + 84 <= b.len() && &b[o + 16..o + 20] == b"TBOS" {
        let (Some(sig), Some(size)) = (rd32(b, o), rd32(b, o + 4)) else { break };
        let name = b[o + 20..o + 84].split(|&c| c == 0).next().map(|x| String::from_utf8_lossy(x).into_owned()).unwrap_or_default();
        v.push(ExsChunk { o, kind: (sig >> 24) & 0xf, name, data: o + 84, size: size as usize });
        o += 84 + size as usize;
    }
    v
}

/// Where the parameter chunk's id list and int16 values are (Sampler list at +4, values at +104).
fn exs_param(s: &[u8]) -> Option<ExsChunk> {
    exs_chunks(s).into_iter().find(|c| c.kind == 4)
}

fn rd16(s: &[u8], o: usize) -> Option<i16> {
    Some(i16::from_le_bytes(s.get(o..o + 2)?.try_into().ok()?))
}

/// Quick Sampler's (u16 id, i16 value) pairs after the parameter chunk's value block (+198).
fn pair16_at(s: &[u8], id: u32) -> Option<usize> {
    let c = exs_param(s)?;
    let end = (c.data + c.size).min(s.len());
    (c.data + 200..end.saturating_sub(3)).step_by(4).find(|&o| rd16(s, o) == Some(id as i16))
}

// ---- Sampler: byte id list + int16 values (in the parameter chunk, or at R10's fixed place) -----

/// Where a Sampler / Quick Sampler keeps its controls: the (id, int32) pair list, or the embedded parameter
/// chunk's byte id list (values: one int16 per id, in list order).
#[derive(Clone, Copy)]
enum Store {
    Pairs,
    List(usize, usize),
}

fn store(kind: Kind, s: &[u8]) -> Option<Store> {
    if pair_count(s) > 0 {
        return Some(Store::Pairs);
    }
    if kind == Kind::DrumKit {
        return None;
    }
    if let Some(c) = exs_param(s) {
        return Some(Store::List(c.data + 4, c.data + 104));
    }
    (kind == Kind::Sampler && s.len() > SAMPLER_VALS_END).then_some(Store::List(SAMPLER_LIST, SAMPLER_VALS))
}

/// The int16 values of the list store: one per id, up to the block's 47 slots.
const LIST_SLOTS: usize = 47;

fn list_index(s: &[u8], list: usize, id: u32) -> Option<usize> {
    s.get(list..list + 100)?.iter().take_while(|&&b| b != 0).position(|&b| b as u32 == id)
}

fn list_get(s: &[u8], list: usize, vals: usize, id: u32) -> Option<f32> {
    match list_index(s, list, id) {
        Some(i) if i < LIST_SLOTS => rd16(s, vals + 2 * i).map(|x| x as f32),
        Some(_) => None,
        None => (s.len() >= vals + 2 * LIST_SLOTS).then_some(0.0),
    }
}

/// Where Logic stores a control that was at its default: just before this one (Filter 1 On goes before 0xf3,
/// Coarse / Fine / Transpose / Mono before Glide).
fn anchor_of(id: u32) -> u32 {
    if id == 44 {
        243
    } else {
        ANCHOR
    }
}

fn list_put(s: &mut [u8], list: usize, vals: usize, id: u32, v: i16) -> bool {
    let vals_end = vals + 2 * LIST_SLOTS;
    if s.len() < vals_end {
        return false;
    }
    let i = match list_index(s, list, id) {
        Some(i) if i < LIST_SLOTS => i,
        Some(_) => return false,
        None => {
            // not stored yet: insert its id before its anchor and its value into the block (the zero padding after each takes up the shift)
            let Some(k) = list_index(s, list, anchor_of(id)).filter(|&k| k < LIST_SLOTS - 1) else { return false };
            if s[list + 99] != 0 || s[vals_end - 2..vals_end] != [0, 0] {
                return false;
            }
            s.copy_within(list + k..list + 99, list + k + 1);
            s[list + k] = id as u8;
            let v0 = vals + 2 * k;
            s.copy_within(v0..vals_end - 2, v0 + 2);
            k
        }
    };
    let o = vals + 2 * i;
    s[o..o + 2].copy_from_slice(&v.to_le_bytes());
    true
}

// ---- Quick Sampler / Drum Kit Designer: (id, value) int32 pairs ----------------------------

fn rd32(s: &[u8], o: usize) -> Option<u32> {
    Some(u32::from_le_bytes(s.get(o..o + 4)?.try_into().ok()?))
}

fn pair_count(s: &[u8]) -> usize {
    rd32(s, PAIR_COUNT).map_or(0, |n| (n as usize).min(s.len().saturating_sub(PAIRS) / 8))
}

fn pair_at(s: &[u8], id: u32) -> Option<usize> {
    (0..pair_count(s)).map(|k| PAIRS + 8 * k).find(|&o| rd32(s, o) == Some(id))
}

fn pair_get(s: &[u8], id: u32) -> Option<f32> {
    Some(rd32(s, pair_at(s, id)? + 4)? as i32 as f32)
}

fn pair_put(s: &mut [u8], id: u32, v: i32) -> bool {
    let o = match pair_at(s, id) {
        Some(o) => o,
        None => {
            let n = pair_count(s);
            let end = PAIRS + 8 * n;
            if n == 0 || end + 8 > s.len() || s[end..end + 8].iter().any(|&b| b != 0) {
                return false;
            }
            let at = pair_at(s, anchor_of(id)).unwrap_or(end);
            s.copy_within(at..end, at + 8);
            s[at..at + 4].copy_from_slice(&id.to_le_bytes());
            s[PAIR_COUNT..PAIR_COUNT + 4].copy_from_slice(&(n as u32 + 1).to_le_bytes());
            at
        }
    };
    s[o + 4..o + 8].copy_from_slice(&v.to_le_bytes());
    true
}

// ---- Sample Alchemy / Alchemy: text preset ---------------------------------------------------

/// The byte ranges of the number after `key = ` on each line that starts with it.
pub(crate) fn text_numbers(s: &[u8], key: &str) -> Vec<(usize, usize)> {
    let pat = format!("{key} = ");
    let pat = pat.as_bytes();
    let mut out = Vec::new();
    let mut i = 1;
    while i + pat.len() < s.len() {
        if s[i - 1] == b'\n' && &s[i..i + pat.len()] == pat {
            let a = i + pat.len();
            let b = a + s[a..].iter().take_while(|c| c.is_ascii_digit() || matches!(**c, b'.' | b'-')).count();
            if b > a {
                out.push((a, b));
            }
        }
        i += 1;
    }
    out
}

fn text_get(s: &[u8], key: &str) -> Option<f32> {
    let (a, b) = *text_numbers(s, key).first()?;
    std::str::from_utf8(&s[a..b]).ok()?.parse().ok()
}

/// A `key = value` line carries modulation: `value depth count` with count > 0.
fn modulated(s: &[u8], b: usize) -> bool {
    let end = s[b..].iter().position(|&c| c == b'\r' || c == b'\n').map_or(s.len(), |e| b + e);
    let rest = std::str::from_utf8(&s[b..end]).unwrap_or("");
    rest.split_whitespace().nth(1).and_then(|c| c.parse::<u32>().ok()).is_some_and(|c| c > 0)
}

pub(crate) fn text_nth(s: &[u8], key: &str, n: u8, plain: bool) -> Option<f32> {
    let (a, b) = *text_numbers(s, key).get(n as usize)?;
    if plain && modulated(s, b) {
        return None;
    }
    std::str::from_utf8(&s[a..b]).ok()?.parse().ok()
}

/// The n-th `key = text` line's text (SFile, SVAShpe).
pub fn text_value(s: &[u8], key: &str, n: usize) -> Option<String> {
    let pat = format!("\n{key} = ");
    let mut from = 0;
    let mut k = 0;
    while let Some(p) = s[from..].windows(pat.len()).position(|w| w == pat.as_bytes()) {
        let a = from + p + pat.len();
        if k == n {
            let e = s[a..].iter().position(|&c| c == b'\r' || c == b'\n').map_or(s.len(), |e| a + e);
            return Some(String::from_utf8_lossy(&s[a..e]).into_owned());
        }
        k += 1;
        from = a;
    }
    None
}

fn text_put(s: &mut [u8], key: &str, all: bool, v: f64) -> bool {
    let spots = text_numbers(s, key);
    put_spots(s, &spots[..if all { spots.len() } else { spots.len().min(1) }], v)
}

fn put_spots(s: &mut [u8], spots: &[(usize, usize)], v: f64) -> bool {
    let mut done = false;
    for &(a, b) in spots {
        let dec = s[a..b].iter().position(|&c| c == b'.').map_or(0, |p| b - a - p - 1);
        let f = format!("{:.*}", dec, v);
        if f.len() == b - a {
            s[a..b].copy_from_slice(f.as_bytes());
            done = true;
        }
    }
    done
}

// ---- load / save ---------------------------------------------------------------------------

fn raw_get(kind: Kind, s: &[u8], loc: Loc) -> Option<f32> {
    match (kind, loc) {
        (Kind::Sampler | Kind::Quick | Kind::DrumKit, Id(id)) => match store(kind, s)? {
            Store::Pairs => pair_get(s, id).or_else(|| (pair_count(s) > 0).then_some(0.0)),
            Store::List(l, v) => list_get(s, l, v, id),
        },
        (_, Id(_)) => None,
        (_, Text(k, _)) => text_get(s, k),
        (_, Nth(k, n, plain)) => text_nth(s, k, n, plain),
        (_, Pair16(id)) => rd16(s, pair16_at(s, id)? + 2).map(|x| x as f32),
        (_, Rec(zone, f)) => rec_get(s, zone, f),
        (_, RecFlag(zone, f)) => {
            let z = exs_chunks(s).into_iter().find(|c| c.kind == 1 && c.name == zone)?;
            s.get(z.data + f as usize).map(|&b| (b & 1) as f32)
        }
    }
}

fn raw_put(kind: Kind, s: &mut [u8], loc: Loc, raw: f32) -> bool {
    match (kind, loc) {
        (Kind::Sampler | Kind::Quick | Kind::DrumKit, Id(id)) => match store(kind, s) {
            Some(Store::Pairs) => pair_put(s, id, raw.round() as i32),
            Some(Store::List(l, v)) => list_put(s, l, v, id, raw.round().clamp(-32768.0, 32767.0) as i16),
            None => false,
        },
        (_, Id(_)) => false,
        (_, Text(k, all)) => text_put(s, k, all, raw as f64),
        (_, Nth(k, n, _)) => {
            let spots = text_numbers(s, k);
            spots.get(n as usize).is_some_and(|&x| put_spots(s, &[x], raw as f64))
        }
        (_, Pair16(id)) => match pair16_at(s, id) {
            Some(o) => {
                s[o + 2..o + 4].copy_from_slice(&(raw.round() as i16).to_le_bytes());
                if id == 0x12c {
                    mode_marks(s, raw.round() as i32);
                }
                true
            }
            None => false,
        },
        (_, Rec(zone, f)) => rec_put(s, zone, f, raw),
        (_, RecFlag(zone, f)) => {
            let Some(z) = exs_chunks(s).into_iter().find(|c| c.kind == 1 && c.name == zone) else { return false };
            let o = z.data + f as usize;
            if o >= s.len() {
                return false;
            }
            s[o] = (s[o] & !1) | u8::from(raw >= 0.5);
            true
        }
    }
}

// ---- Quick Sampler's zone records (the embedded instrument's zone chunks) -----------------------

/// The sample's length in frames: the History zone's end.
fn rec_total(s: &[u8], cs: &[ExsChunk]) -> Option<u32> {
    let h = cs.iter().find(|c| c.kind == 1 && c.name.starts_with("History"))?;
    rd32(s, h.data + 16).filter(|&n| n > 0)
}

fn rec_get(s: &[u8], zone: &str, f: u16) -> Option<f32> {
    let cs = exs_chunks(s);
    let total = rec_total(s, &cs)?;
    let z = cs.iter().find(|c| c.kind == 1 && c.name == zone)?;
    Some(rd32(s, z.data + f as usize)? as f32 / total as f32)
}

/// The mode's mark in the name table (R11: 0x01 on the current mode's entry, 0x11 on the other three; the byte
/// 71 after each entry's 'TBOS').
fn mode_marks(s: &mut [u8], mode: i32) {
    let cur = match mode {
        0 => "Classic",
        1 => "OneShot",
        _ => "Slicer",
    };
    for name in ["Slicer", "History", "Classic", "OneShot"] {
        let pat = [b"TBOS".as_slice(), name.as_bytes(), &[0]].concat();
        if let Some(p) = s.windows(pat.len()).position(|w| w == pat.as_slice()) {
            if let Some(b) = s.get_mut(p + 71) {
                *b = if name == cur { 0x01 } else { 0x11 };
            }
        }
    }
}

/// A marker written to the Classic zone; every other zone (Slicer, One Shot, the slices) whose same marker
/// stood at the old frame follows, as Logic moves them together (a start also takes the loop start that
/// stood on it).
fn rec_put(s: &mut [u8], zone: &str, f: u16, ratio: f32) -> bool {
    let cs = exs_chunks(s);
    let Some(total) = rec_total(s, &cs) else { return false };
    let Some(z) = cs.iter().find(|c| c.kind == 1 && c.name == zone) else { return false };
    let Some(old) = rd32(s, z.data + f as usize) else { return false };
    let new = (ratio.clamp(0.0, 1.0) as f64 * total as f64).round() as u32;
    if new == old {
        return true;
    }
    // (the loop markers follow only in the three mode zones, a slice zone's are its own)
    let fields: &[u16] = if f == 12 { &[12, 20] } else { &[f] };
    for c in cs.iter().filter(|c| c.kind == 1 && !c.name.starts_with("History")) {
        for &g in fields {
            let o = c.data + g as usize;
            let loops = matches!(g, 20 | 24) && !c.name.ends_with(" Zone");
            if !loops && (rd32(s, o) == Some(old) || (c.o == z.o && g == f)) {
                s[o..o + 4].copy_from_slice(&new.to_le_bytes());
            }
        }
    }
    true
}

/// A loaded state and the Studio value each tie had once loaded.
#[derive(Clone, Debug)]
pub struct LogicState {
    kind: Kind,
    seen: Vec<Option<u32>>,
    /// Alchemy: the structured settings (routes, MSEG, arp lanes, effects) as loaded (logic_alch).
    alch: Vec<u32>,
}

impl LogicState {
    /// Sets the Studio parameters from Logic's state (`set`), then notes what they read back as (`get`).
    pub fn load(kind: Kind, state: &[u8], mut set: impl FnMut(u32, f32), get: impl Fn(u32) -> f32) -> LogicState {
        let ties = ties(kind);
        let mut seen = Vec::with_capacity(ties.len());
        for tie in ties {
            match raw_get(kind, state, tie.loc) {
                Some(x) => {
                    set(tie.id, tie.conv.to_studio(x));
                    seen.push(Some(get(tie.id).to_bits()));
                }
                None => seen.push(None),
            }
        }
        LogicState { kind, seen, alch: Vec::new() }
    }

    /// Notes the loaded values again (after the stand-in filled in what Logic's state can't give it).
    pub fn resnap(&mut self, get: impl Fn(u32) -> f32) {
        for (k, tie) in ties(self.kind).iter().enumerate() {
            if let Some(v) = self.seen.get_mut(k).and_then(|x| x.as_mut()) {
                *v = get(tie.id).to_bits();
            }
        }
    }

    /// `state` with each tied control whose Studio value changed since the load written; every other byte as it was.
    pub fn save(&self, state: &[u8], get: impl Fn(u32) -> f32) -> Vec<u8> {
        let mut out = state.to_vec();
        for (k, tie) in ties(self.kind).iter().enumerate() {
            let v = get(tie.id);
            if self.seen.get(k).copied().flatten().map_or(true, |s| s == v.to_bits()) {
                continue;
            }
            raw_put(self.kind, &mut out, tie.loc, tie.conv.to_logic(v));
        }
        if self.kind == Kind::Alchemy && !self.alch.is_empty() {
            out = crate::logic_alch::save(&out, &self.alch, &get);
        }
        out
    }
}

// ---- the stand-in side ---------------------------------------------------------------------

/// The state kind of a Logic plug-in name (lg-core plugin::STATE_UNITS).
pub fn kind_for(name: &str) -> Option<Kind> {
    Some(match name {
        "Sampler" => Kind::Sampler,
        "Quick Sampler" => Kind::Quick,
        "Drum Kit Designer" => Kind::DrumKit,
        "Sample Alchemy" => Kind::SampleAlchemy,
        "Alchemy" => Kind::Alchemy,
        _ => return None,
    })
}

/// Loads Logic's `state` (an AuCU payload) into the stand-in `p`.
/// Quick Sampler's controls on Studio's Sampler (a matched sound standing in for a sample
/// that isn't here): Amp Volume -> Output Volume, Coarse -> Transpose, Fine -> Fine Tune (the
/// filter's resonance has no Sampler knob of the same scale: left out).
fn quick_alias(id: u32) -> u32 {
    match id {
        13 => 0,
        1000 => 10,
        1001 => 11,
        _ => u32::MAX,
    }
}

/// The stand-in's id for a tie's id (the same, but Quick Sampler on a Sampler).
fn id_on<P: lg_dsp::Plugin + ?Sized>(p: &P, kind: Kind) -> fn(u32) -> u32 {
    if kind == Kind::Quick && !p.params().iter().any(|q| q.id == 1000) {
        quick_alias
    } else {
        |id| id
    }
}

pub fn apply<P: lg_dsp::Instrument + ?Sized>(p: &mut P, kind: Kind, state: &[u8]) -> LogicState {
    let map = id_on(p, kind);
    let cell = std::cell::RefCell::new(p);
    // (only the stand-in's own controls: a kit stand-in has no Studio Drum Kit mixer, say)
    let mut ls = LogicState::load(
        kind,
        state,
        |id, v| {
            let id = map(id);
            let mut p = cell.borrow_mut();
            if p.params().iter().any(|q| q.id == id) {
                p.set(id, v);
            }
        },
        |id| cell.borrow().get(map(id)),
    );
    if kind == Kind::Alchemy {
        alchemy_sources(state, |id, v| cell.borrow_mut().set(id, v));
        let have: std::collections::HashSet<u32> = cell.borrow().params().iter().map(|q| q.id).collect();
        crate::logic_alch::load(state, &mut |id, v| {
            if have.contains(&id) {
                cell.borrow_mut().set(id, v);
            }
        });
        // (what the stand-in plays in place of a missing sample isn't an edit)
        ls.resnap(|id| cell.borrow().get(map(id)));
        ls.alch = crate::logic_alch::snapshot(&|id| cell.borrow().get(id));
    }
    {
        let mut g = cell.borrow_mut();
        quick_sampler_extras(&mut **g, kind, state);
        sampler_zones(&mut **g, kind, state);
    }
    ls
}

fn cstr(b: &[u8]) -> String {
    String::from_utf8_lossy(b.split(|&c| c == 0).next().unwrap_or(&[])).into_owned()
}

/// The audio file a Quick Sampler's state names (its embedded sample record: folder at +80, file name at +336 of
/// the record's data), where it is on this computer: as saved, or under the imported library's roots.
pub fn quick_sample_file(state: &[u8]) -> Option<std::path::PathBuf> {
    let c = exs_chunks(state).into_iter().find(|c| c.kind == 3)?;
    let dir = cstr(state.get(c.data + 80..c.data + 336)?);
    let file = cstr(state.get(c.data + 336..c.data + 592)?);
    let direct = std::path::Path::new(&dir).join(&file);
    if direct.is_file() {
        return Some(direct);
    }
    crate::sampler::reroot(&direct)
}

/// Quick Sampler: its audio (when the file is here and nothing is loaded) and, in Slice mode, the Slice pane's
/// defaults Logic shows (Transient, Sensitivity 100, Start Key C1, Chromatic: R11 sample 06 stores no byte for them).
fn quick_sampler_extras<P: lg_dsp::Instrument + ?Sized>(p: &mut P, kind: Kind, state: &[u8]) {
    if kind != Kind::Quick {
        return;
    }
    let slice = pair16_at(state, 0x12c).and_then(|o| rd16(state, o + 2)) == Some(2);
    let Some(q) = p.as_any_mut().and_then(|a| a.downcast_mut::<crate::quick::QuickSampler>()) else { return };
    if slice {
        use crate::quick as qk;
        lg_dsp::Plugin::set(q, qk::SLICE_MODE, 0.0);
        lg_dsp::Plugin::set(q, qk::SENSITIVITY, 1.0);
        lg_dsp::Plugin::set(q, qk::START_KEY, 36.0);
        lg_dsp::Plugin::set(q, qk::KEY_MAPPING, 0.0);
    }
    if q.audio().is_none() {
        if let Some(a) = quick_sample_file(state).and_then(|f| crate::wav::read_audio(&f).ok()) {
            q.replace_audio(a);
        }
    }
}

/// Sampler: the zones of the instrument embedded in the state (once a zone was edited), when their sample files
/// can be found; otherwise the stand-in keeps the sound it has.
fn sampler_zones<P: lg_dsp::Instrument + ?Sized>(p: &mut P, kind: Kind, state: &[u8]) {
    if kind != Kind::Sampler || !exs_chunks(state).iter().any(|c| c.kind == 1) {
        return;
    }
    let Some(sm) = p.as_any_mut().and_then(|a| a.downcast_mut::<crate::sampler::Sampler>()) else { return };
    if let Ok(new) = crate::sampler::Sampler::from_exs_bytes(state, &[], 48000.0) {
        sm.set_zones(new.zones().to_vec());
    }
}

/// `state` with the embedded instrument's zones (matched by name) written back: root key, key range, velocity
/// range and the loop switch, where they differ from what the state holds; every other byte as it was.
pub fn resave_zones(state: &[u8], zones: &[crate::sampler::ExsZone]) -> Vec<u8> {
    let mut out = state.to_vec();
    for c in exs_chunks(state).iter().filter(|c| c.kind == 1) {
        let Some(z) = zones.iter().find(|z| z.name == c.name) else { continue };
        let d = c.data;
        if d + 34 > out.len() {
            continue;
        }
        let cur = |at: usize| out[d + at];
        // (compared as parse_exs reads them: velocity 0 reads as 1, keys cap at 127)
        let now = [cur(1).min(127), cur(6).min(127), cur(7).min(127), cur(9).clamp(1, 127), cur(10).clamp(1, 127)];
        let new = [z.root, z.lokey, z.hikey, z.lovel, z.hivel];
        for (k, at) in [1usize, 6, 7, 9, 10].into_iter().enumerate() {
            if new[k] != now[k] {
                out[d + at] = new[k];
            }
        }
        if (out[d + 33] & 1 != 0) != z.loop_on {
            out[d + 33] = (out[d + 33] & !1) | u8::from(z.loop_on);
        }
    }
    out
}

/// A sample file the text preset names is on this computer (as saved, or under the imported
/// library's roots).
fn sample_here(file: &str, data_loc: Option<&str>) -> bool {
    let p = std::path::Path::new(file);
    p.is_file() || data_loc.is_some_and(|d| std::path::Path::new(d).join(file).is_file()) || crate::sampler::reroot(p).is_some()
}

/// Alchemy's sources beyond their numbers: each VA wave by its file's name (Saw.raw -> Saw), and
/// never a silent source: one switched on with no element running here (none on, or only the
/// spectral / granular elements of a sample that isn't on this computer) plays Alchemist's VA
/// oscillator, the closest built-in source.
fn alchemy_sources(state: &[u8], mut set: impl FnMut(u32, f32)) {
    let on = |k: &str, s: u8| text_nth(state, k, s, false).is_some_and(|x| x >= 0.5);
    let data_loc = text_value(state, "DataLoc", 0);
    for s in 0..4u8 {
        let u = s as u32;
        if let Some(shape) = text_value(state, "SVAShpe", s as usize) {
            let stem = std::path::Path::new(&shape).file_stem().map(|x| x.to_string_lossy().to_lowercase()).unwrap_or_default();
            let names = crate::alchemy::VA_SHAPES;
            if let Some(i) = names.iter().position(|n| n.to_lowercase() == stem).or_else(|| names.iter().position(|n| !stem.is_empty() && n.to_lowercase().contains(&stem))) {
                set(301 + u, i as f32);
            }
        }
        if !on("SOn", s) || on("SAdOn", s) || on("SVAOn", s) || on("SNsOn", s) {
            continue;
        }
        let file = text_value(state, "SFile", s as usize).unwrap_or_default();
        let sampled = on("SSpOn", s) || on("SGrOn", s);
        if sampled && !file.trim().is_empty() && sample_here(file.trim(), data_loc.as_deref()) {
            continue;
        }
        set(297 + u, 1.0);
        if sampled {
            set(309 + u, 0.0);
            set(313 + u, 0.0);
        }
    }
}

/// Logic's state for the stand-in's values: `p` freshly loaded from `state` (apply), then
/// `edits` made; the edited controls patched into `state`, every other byte as it was.
pub fn resave<P: lg_dsp::Instrument + ?Sized>(p: &mut P, kind: Kind, state: &[u8], edits: &[(u32, f32)]) -> Vec<u8> {
    let ls = apply(p, kind, state);
    for &(id, v) in edits {
        p.set(id, v);
    }
    let map = id_on(p, kind);
    ls.save(state, |id| p.get(map(id)))
}

/// Studio's engine name for a kind's stand-in (by_logic_name).
pub fn standin_of(kind: Kind) -> &'static str {
    match kind {
        Kind::Sampler => "Sampler",
        Kind::Quick => "Quick Sampler",
        Kind::DrumKit => "Drum Kit Designer",
        Kind::SampleAlchemy => "Sample Alchemy",
        Kind::Alchemy => "Alchemy",
    }
}
