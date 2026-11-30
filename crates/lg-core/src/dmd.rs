//! Drum Machine Designer as Logic has it: a track-based meta-instrument built on a Summing track
//! stack, not a plug-in. The stack's main track carries the DMD (the kit: name, how the pads
//! are selected); every subtrack is one pad, with its own channel strip, instrument and
//! plug-ins. Notes on the main track (regions or live playing) are distributed to the
//! subtracks by pad input note; notes on a subtrack go straight to its instrument, unaltered,
//! so it can be played chromatically and polyphonically.
//!
//! This file is the project data and the pure rules (pad lookup, note distribution, Separate
//! by Note Pitch, kit and kit piece patches as text). The app (lg-app dmdstack.rs) makes the
//! tracks, the instruments and the window.

use std::collections::BTreeMap;

use crate::events::Note;
use crate::project::{Region, Track};

/// The first pad's note (C1) and the number of pads (three pages of 16).
pub const FIRST_PAD: u8 = 36;
pub const PADS: usize = 48;
/// A new pad plays its instrument at this note (middle C: samplers' root).
pub const DEFAULT_OUT: u8 = 60;

/// The kit: kept on the stack's main track.
#[derive(Clone, Debug, PartialEq)]
pub struct DmdMain {
    pub kit_name: String,
    /// Action ▸ Select Channel Strip by Pad: a pad click shows the subtrack's channel strip while
    /// the main track keeps the focus, so played notes still reach every subtrack.
    pub select_by_pad: bool,
}

impl Default for DmdMain {
    fn default() -> Self {
        DmdMain { kit_name: "Drum Machine Designer".into(), select_by_pad: false }
    }
}

/// One pad: kept on its subtrack.
#[derive(Clone, Debug, PartialEq)]
pub struct DmdSub {
    /// The pad's input note (the main track's note that triggers it).
    pub note: u8,
    /// The note its instrument is played at when triggered from the main track.
    pub out_note: u8,
    /// The kit piece icon (a Track Icon palette name; "" = the default).
    pub icon: String,
    /// The instrument follows the played pitch (needed for chromatic playing).
    pub key_tracking: bool,
    /// The instrument's voices (1 = mono).
    pub poly: u8,
    /// Emptied with Clear Pad: the subtrack stays, with no sound, and shows no +.
    pub emptied: bool,
}

impl DmdSub {
    pub fn new(note: u8) -> DmdSub {
        DmdSub { note, out_note: DEFAULT_OUT, icon: String::new(), key_tracking: false, poly: 1, emptied: false }
    }
    /// Played chromatically and polyphonically on the subtrack: key tracking on and more than
    /// one voice.
    pub fn chromatic_polyphonic(&self) -> bool {
        self.key_tracking && self.poly > 1
    }
}

/// The voices a polyphony setting can be (the Quick Sampler's list).
pub const POLY_STEPS: &[u8] = &[1, 2, 3, 4, 5, 6, 8, 12, 16, 24, 32, 48, 64];

/// The next polyphony step up (or down) from `p`.
pub fn poly_step(p: u8, up: bool) -> u8 {
    let i = POLY_STEPS.iter().position(|&x| x >= p).unwrap_or(POLY_STEPS.len() - 1);
    let j = if up { (i + 1).min(POLY_STEPS.len() - 1) } else { i.saturating_sub(1) };
    POLY_STEPS[j]
}

// ---------------------------------------------------------------------------------------------
// finding the stack

/// The DMD main track `i` belongs to: `i` itself, or the main track of the stack it is a
/// subtrack of.
pub fn main_of(tracks: &[Track], i: usize) -> Option<usize> {
    let t = tracks.get(i)?;
    if t.extra.dmd.is_some() && t.extra.stack.is_some() {
        return Some(i);
    }
    if t.extra.dmd_sub.is_some() {
        let m = crate::arrange::parent(tracks, i)?;
        return tracks[m].extra.dmd.is_some().then_some(m);
    }
    None
}

/// The pad subtracks of main track `main`, in track order: (track index, pad).
pub fn subs(tracks: &[Track], main: usize) -> Vec<(usize, &DmdSub)> {
    if tracks.get(main).is_none_or(|t| t.extra.dmd.is_none()) {
        return Vec::new();
    }
    crate::arrange::members(tracks, main).filter_map(|j| tracks[j].extra.dmd_sub.as_ref().map(|s| (j, s))).collect()
}

/// The subtrack that owns pad `note`.
pub fn sub_for(tracks: &[Track], main: usize, note: u8) -> Option<usize> {
    subs(tracks, main).into_iter().find(|(_, s)| s.note == note).map(|(j, _)| j)
}

/// The lowest pad note nobody owns yet.
pub fn free_note(tracks: &[Track], main: usize) -> Option<u8> {
    let used: Vec<u8> = subs(tracks, main).iter().map(|(_, s)| s.note).collect();
    (0..PADS).map(|k| FIRST_PAD + k as u8).find(|n| !used.contains(n))
}

// ---------------------------------------------------------------------------------------------
// distributing notes

/// What the main track's pitch `pitch` plays on subtracks: (subtrack index, the pitch its
/// instrument gets). Key tracking subtracks get the pad's output note too (the pad triggers
/// the piece at its root); pads without a subtrack are not here (the kit's own sound plays).
pub fn route_pitch(tracks: &[Track], main: usize, pitch: u8) -> Vec<(usize, u8)> {
    subs(tracks, main).into_iter().filter(|(_, s)| s.note == pitch).map(|(j, s)| (j, s.out_note)).collect()
}

/// The main track's notes (start, end, pitch, velocity) distributed to the subtracks: the notes
/// a subtrack owns leave `notes` and come back per subtrack at the pad's output note.
pub fn distribute(tracks: &[Track], main: usize, notes: &mut Vec<(u32, u32, u8, u8)>) -> BTreeMap<usize, Vec<(u32, u32, u8, u8)>> {
    let mut out: BTreeMap<usize, Vec<(u32, u32, u8, u8)>> = BTreeMap::new();
    let table = subs(tracks, main);
    if table.is_empty() {
        return out;
    }
    notes.retain(|&(a, b, p, v)| match table.iter().find(|(_, s)| s.note == p) {
        Some((j, s)) => {
            out.entry(*j).or_default().push((a, b, s.out_note, v));
            false
        }
        None => true,
    });
    out
}

/// Edit ▸ Separate MIDI Events ▸ By Note Pitch on a main-track region (also Control-click ▸
/// Convert ▸ Separate by Note Pitch): one region per pitch, for the subtrack of the pad
/// with that input note. The notes keep their pitch (a subtrack plays them unaltered).
pub fn separate_by_pitch(r: &Region) -> BTreeMap<u8, Region> {
    let mut by: BTreeMap<u8, Vec<Note>> = BTreeMap::new();
    for n in &r.notes {
        by.entry(n.pitch).or_default().push(*n);
    }
    by.into_iter()
        .map(|(p, notes)| {
            let mut reg = r.clone();
            reg.name = format!("{} {}", r.name, note_name(p));
            reg.notes = notes;
            (p, reg)
        })
        .collect()
}

/// "C3"-style name (middle C = C3), for region and pad names.
pub fn note_name(n: u8) -> String {
    const N: [&str; 12] = ["C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B"];
    format!("{}{}", N[(n % 12) as usize], n as i32 / 12 - 2)
}

// ---------------------------------------------------------------------------------------------
// kit and kit piece patches

/// A subtrack with its plug-ins, as saved in a kit piece patch (and, per pad, in a kit patch).
#[derive(Clone, Debug, PartialEq, Default)]
pub struct KitPiece {
    pub name: String,
    pub icon: String,
    /// The pad's instrument (as the track's choice: plug-in name, then any files).
    pub instrument: String,
    /// The instrument's settings (id, value).
    pub params: Vec<(u32, f32)>,
    pub key_tracking: bool,
    pub poly: u8,
    pub out_note: u8,
    /// The subtrack's effect plug-ins (name, settings).
    pub inserts: Vec<(String, Vec<f32>)>,
    pub volume_db: f32,
    pub pan: f32,
}

/// A kit patch: the main track and all subtracks with their plug-ins.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct KitPatch {
    pub name: String,
    /// (pad input note, subtrack)
    pub pieces: Vec<(u8, KitPiece)>,
    pub main_inserts: Vec<(String, Vec<f32>)>,
}

fn esc(s: &str) -> String {
    s.replace('\\', "\\\\").replace('\t', "\\t").replace('\n', "\\n")
}

fn unesc(s: &str) -> String {
    let mut o = String::new();
    let mut it = s.chars();
    while let Some(c) = it.next() {
        if c == '\\' {
            match it.next() {
                Some('t') => o.push('\t'),
                Some('n') => o.push('\n'),
                Some(x) => o.push(x),
                None => {}
            }
        } else {
            o.push(c);
        }
    }
    o
}

fn floats(v: &[f32]) -> String {
    v.iter().map(|x| x.to_string()).collect::<Vec<_>>().join(",")
}

fn parse_floats(s: &str) -> Vec<f32> {
    s.split(',').filter_map(|x| x.parse().ok()).collect()
}

fn piece_line(note: u8, p: &KitPiece) -> String {
    let params = p.params.iter().map(|(i, v)| format!("{i}:{v}")).collect::<Vec<_>>().join(",");
    let ins = p.inserts.iter().map(|(n, v)| format!("{}={}", esc(n).replace([';', '='], "_"), floats(v))).collect::<Vec<_>>().join(";");
    format!("piece\t{note}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}", esc(&p.name), esc(&p.icon), p.key_tracking as u8, p.poly, p.out_note, p.volume_db, p.pan, esc(&p.instrument), params, ins)
}

fn parse_piece(l: &str) -> Option<(u8, KitPiece)> {
    let f: Vec<&str> = l.split('\t').collect();
    if f.len() < 12 || f[0] != "piece" {
        return None;
    }
    let params = f[10].split(',').filter_map(|x| x.split_once(':')).filter_map(|(a, b)| Some((a.parse().ok()?, b.parse().ok()?))).collect();
    let inserts = f[11].split(';').filter(|x| !x.is_empty()).filter_map(|x| x.split_once('=')).map(|(n, v)| (n.to_string(), parse_floats(v))).collect();
    Some((
        f[1].parse().ok()?,
        KitPiece { name: unesc(f[2]), icon: unesc(f[3]), key_tracking: f[4] == "1", poly: f[5].parse().unwrap_or(1), out_note: f[6].parse().unwrap_or(DEFAULT_OUT), volume_db: f[7].parse().unwrap_or(0.0), pan: f[8].parse().unwrap_or(0.0), instrument: unesc(f[9]), params, inserts },
    ))
}

impl KitPiece {
    /// The kit piece patch file's text (saved in User Kit Piece Patches).
    pub fn to_text(&self) -> String {
        format!("BRAMBLE-DMD-KIT-PIECE 1\n{}\n", piece_line(0, self))
    }
    pub fn from_text(t: &str) -> Option<KitPiece> {
        let mut lines = t.lines();
        if lines.next()? != "BRAMBLE-DMD-KIT-PIECE 1" {
            return None;
        }
        lines.find_map(parse_piece).map(|x| x.1)
    }
}

impl KitPatch {
    /// The kit patch file's text (saved in User Kit Patches).
    pub fn to_text(&self) -> String {
        let mut s = format!("BRAMBLE-DMD-KIT 1\nkit\t{}\n", esc(&self.name));
        for (n, v) in &self.main_inserts {
            s += &format!("main-insert\t{}\t{}\n", esc(n), floats(v));
        }
        for (note, p) in &self.pieces {
            s += &piece_line(*note, p);
            s.push('\n');
        }
        s
    }
    pub fn from_text(t: &str) -> Option<KitPatch> {
        let mut lines = t.lines();
        if lines.next()? != "BRAMBLE-DMD-KIT 1" {
            return None;
        }
        let mut k = KitPatch::default();
        for l in lines {
            if let Some(n) = l.strip_prefix("kit\t") {
                k.name = unesc(n);
            } else if let Some(r) = l.strip_prefix("main-insert\t") {
                if let Some((n, v)) = r.split_once('\t') {
                    k.main_inserts.push((unesc(n), parse_floats(v)));
                }
            } else if let Some(p) = parse_piece(l) {
                k.pieces.push(p);
            }
        }
        Some(k)
    }
}

// ---------------------------------------------------------------------------------------------
// the project file's lines (Studio's sidecar)

impl DmdMain {
    pub fn to_line(&self) -> String {
        format!("{}\t{}", self.select_by_pad as u8, esc(&self.kit_name))
    }
    pub fn from_line(l: &str) -> DmdMain {
        let (a, b) = l.split_once('\t').unwrap_or(("0", l));
        DmdMain { kit_name: unesc(b), select_by_pad: a == "1" }
    }
}

impl DmdSub {
    pub fn to_line(&self) -> String {
        format!("{}\t{}\t{}\t{}\t{}\t{}", self.note, self.out_note, self.key_tracking as u8, self.poly, self.emptied as u8, esc(&self.icon))
    }
    pub fn from_line(l: &str) -> Option<DmdSub> {
        let f: Vec<&str> = l.splitn(6, '\t').collect();
        if f.len() < 5 {
            return None;
        }
        Some(DmdSub { note: f[0].parse().ok()?, out_note: f[1].parse().unwrap_or(DEFAULT_OUT), key_tracking: f[2] == "1", poly: f[3].parse().unwrap_or(1), emptied: f[4] == "1", icon: unesc(f.get(5).copied().unwrap_or("")) })
    }
}

/// The sidecar lines for every DMD track: "dmd<TAB>index<TAB>main|sub<TAB>…".
pub fn sidecar_lines(tracks: &[Track]) -> String {
    let mut o = String::new();
    for (i, t) in tracks.iter().enumerate() {
        if let Some(m) = &t.extra.dmd {
            o += &format!("dmd\t{i}\tmain\t{}\n", m.to_line());
        }
        if let Some(s) = &t.extra.dmd_sub {
            o += &format!("dmd\t{i}\tsub\t{}\n", s.to_line());
        }
    }
    o
}

/// One sidecar line (after "dmd"): the track's index and the rest. True when it applied.
pub fn apply_line(tracks: &mut [Track], index: &str, rest: &str) -> bool {
    let Ok(i) = index.parse::<usize>() else { return false };
    let Some(t) = tracks.get_mut(i) else { return false };
    match rest.split_once('\t') {
        Some(("main", r)) => {
            t.extra.dmd = Some(DmdMain::from_line(r));
            true
        }
        Some(("sub", r)) => match DmdSub::from_line(r) {
            Some(s) => {
                t.extra.dmd_sub = Some(s);
                true
            }
            None => false,
        },
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::arrange::{Stack, StackKind};
    use crate::project::TrackKind;

    fn stack(n: usize) -> Vec<Track> {
        let mut t = vec![Track::new("Kit", TrackKind::Instrument)];
        t[0].extra.stack = Some(Stack { kind: StackKind::Summing, open: true });
        t[0].extra.dmd = Some(DmdMain::default());
        for k in 0..n {
            let mut s = Track::new(&format!("Pad {k}"), TrackKind::Instrument);
            s.extra.depth = 1;
            s.extra.dmd_sub = Some(DmdSub::new(FIRST_PAD + k as u8));
            t.push(s);
        }
        t.push(Track::new("Other", TrackKind::Instrument));
        t
    }

    fn region(pitches: &[u8]) -> Region {
        Region { name: "R".into(), start: 0, length: 3840, notes: pitches.iter().enumerate().map(|(i, &p)| Note { channel: 0, pitch: p, velocity: 100, pos: i as u32 * 480, len: 240, muted: false }).collect(), audio: None, muted: false, source: None, origin: None, props: Default::default(), ext: Default::default() }
    }

    #[test]
    fn finds_subs_and_main() {
        let t = stack(3);
        assert_eq!(subs(&t, 0).len(), 3);
        assert_eq!(main_of(&t, 2), Some(0));
        assert_eq!(main_of(&t, 0), Some(0));
        assert_eq!(main_of(&t, 4), None);
        assert_eq!(sub_for(&t, 0, 37), Some(2));
        assert_eq!(free_note(&t, 0), Some(39));
    }

    #[test]
    fn main_notes_reach_subtracks() {
        let mut t = stack(2);
        t[1].extra.dmd_sub.as_mut().unwrap().out_note = 62;
        let mut notes = vec![(0, 100, 36, 90), (100, 200, 37, 80), (200, 300, 50, 70)];
        let d = distribute(&t, 0, &mut notes);
        assert_eq!(notes, vec![(200, 300, 50, 70)]);
        assert_eq!(d[&1], vec![(0, 100, 62, 90)]);
        assert_eq!(d[&2], vec![(100, 200, 60, 80)]);
        assert_eq!(route_pitch(&t, 0, 36), vec![(1, 62)]);
        assert!(route_pitch(&t, 0, 60).is_empty());
    }

    #[test]
    fn separates_by_pitch() {
        let r = region(&[36, 37, 36, 40]);
        let s = separate_by_pitch(&r);
        assert_eq!(s.len(), 3);
        assert_eq!(s[&36].notes.len(), 2);
        assert!(s[&37].name.contains("C"));
    }

    #[test]
    fn chromatic_needs_key_tracking_and_voices() {
        let mut s = DmdSub::new(36);
        assert!(!s.chromatic_polyphonic());
        s.key_tracking = true;
        assert!(!s.chromatic_polyphonic());
        s.poly = poly_step(s.poly, true);
        assert!(s.chromatic_polyphonic());
        assert_eq!(poly_step(64, true), 64);
        assert_eq!(poly_step(1, false), 1);
    }

    #[test]
    fn patches_round_trip() {
        let p = KitPiece { name: "Kick\tOne".into(), icon: "Drum Kit".into(), instrument: "Quick Sampler\u{1f}/a/b.wav".into(), params: vec![(1, 60.0), (13, -3.5)], key_tracking: true, poly: 4, out_note: 62, inserts: vec![("Compressor".into(), vec![1.0, 2.5])], volume_db: -2.0, pan: 0.25 };
        assert_eq!(KitPiece::from_text(&p.to_text()), Some(p.clone()));
        let k = KitPatch { name: "My Kit".into(), pieces: vec![(36, p.clone()), (38, KitPiece { name: "Snare".into(), poly: 1, out_note: 60, ..Default::default() })], main_inserts: vec![("Channel EQ".into(), vec![0.5])] };
        assert_eq!(KitPatch::from_text(&k.to_text()), Some(k));
        assert!(KitPatch::from_text("junk").is_none());
    }

    #[test]
    fn sidecar_round_trip() {
        let mut t = stack(2);
        t[0].extra.dmd.as_mut().unwrap().kit_name = "Big\nKit".into();
        t[0].extra.dmd.as_mut().unwrap().select_by_pad = true;
        t[2].extra.dmd_sub.as_mut().unwrap().icon = "Claps".into();
        t[2].extra.dmd_sub.as_mut().unwrap().emptied = true;
        let text = sidecar_lines(&t);
        let mut u = stack(2);
        u[0].extra.dmd = None;
        u[1].extra.dmd_sub = None;
        u[2].extra.dmd_sub = None;
        for l in text.lines() {
            let mut it = l.splitn(3, '\t');
            it.next();
            let (a, b) = (it.next().unwrap(), it.next().unwrap());
            assert!(apply_line(&mut u, a, b));
        }
        assert_eq!(u[0].extra.dmd, t[0].extra.dmd);
        assert_eq!(u[2].extra.dmd_sub, t[2].extra.dmd_sub);
        assert_eq!(u[1].extra.dmd_sub, t[1].extra.dmd_sub);
    }
}
