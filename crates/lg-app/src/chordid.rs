//! Chord ID (Logic Pro 13, "Analyze the chords in audio or MIDI regions"): Chords ▸ Analyze
//! Chords finds the chords a region plays (MIDI: its notes; audio: the pitch classes heard)
//! and adds them to the region as region chords, one a bar; Apply Region Chords to Chord Track
//! puts them on the Chord track as a chord group per region, replacing the Chord track's chords
//! for the region's length. Also the Session Player Editor's Chords menu names: Copy All / Paste
//! All / Delete All Region Chords, Apply Chords from Chord Track, Default Chord Progression for
//! New Regions.

use std::collections::BTreeSet;

use lg_players::chords::Chord;

use crate::app::App;

pub const COMMANDS: &[&str] = &[
    "Analyze Chords",
    "Apply Region Chords to Chord Track",
    "Apply Chords from Chord Track",
    "Copy All Region Chords",
    "Paste All Region Chords",
    "Delete All Region Chords",
    "Default Chord Progression for New Regions",
    "Analyze Key Signature",
];

/// The chord shapes Chord ID knows (intervals mask), the simple ones first.
const SHAPES: [u16; 10] = [
    lg_players::chords::MAJOR,
    lg_players::chords::MINOR,
    lg_players::chords::DOM7,
    lg_players::chords::MAJ7,
    lg_players::chords::MIN7,
    lg_players::chords::DIM,
    lg_players::chords::SUS4,
    lg_players::chords::SUS2,
    lg_players::chords::AUG,
    0x081,
];

/// The chord that best fits a pitch-class profile (weights per pitch class; `bass`: the
/// lowest pitch class heard, preferred as the root). None when there's (almost) nothing.
pub fn best_chord(w: &[f32; 12], bass: Option<u8>) -> Option<Chord> {
    let total: f32 = w.iter().sum();
    if total <= 1e-6 {
        return None;
    }
    let mut best: Option<(f32, Chord)> = None;
    for root in 0..12u8 {
        for (k, &mask) in SHAPES.iter().enumerate() {
            let mut inside = 0.0;
            let mut outside = 0.0;
            let mut missing = 0;
            for pc in 0..12u8 {
                let iv = (pc + 12 - root) % 12;
                let x = w[pc as usize] / total;
                if mask & (1 << iv) != 0 {
                    inside += x;
                    if x < 0.02 {
                        missing += 1;
                    }
                } else {
                    outside += x;
                }
            }
            // (a shape's notes all heard; the simpler shape wins a tie; the bass as root helps)
            let mut score = inside - outside - 0.25 * missing as f32 - 0.01 * k as f32;
            if bass == Some(root) {
                score += 0.08;
            }
            if best.is_none_or(|b| score > b.0) {
                best = Some((score, Chord { root, mask, bass: None }));
            }
        }
    }
    best.map(|b| b.1)
}

/// A MIDI region's chords, one a bar from `start` (`bars` of them): the notes sounding in each
/// bar, weighted by how long and how loud. A bar with no notes keeps the chord before it.
pub fn midi_chords(notes: &[lg_core::events::Note], start: u32, bar: u32, bars: u32) -> Vec<Chord> {
    let mut out: Vec<Chord> = Vec::new();
    for b in 0..bars {
        let (a, e) = (start + b * bar, start + (b + 1) * bar);
        let mut w = [0f32; 12];
        let mut low: Option<u8> = None;
        for n in notes.iter().filter(|n| !n.muted) {
            let (s, f) = (n.pos.max(a), (n.pos + n.len).min(e));
            if f <= s {
                continue;
            }
            w[(n.pitch % 12) as usize] += (f - s) as f32 * (0.3 + n.velocity as f32 / 127.0);
            if low.is_none_or(|l| n.pitch < l) {
                low = Some(n.pitch);
            }
        }
        match best_chord(&w, low.map(|l| l % 12)) {
            Some(c) => out.push(c),
            None => {
                if let Some(&c) = out.last() {
                    out.push(c);
                }
            }
        }
    }
    out
}

/// The pitch-class profile of mono samples at `rate` (Goertzel at the semitones from C2 to B6).
pub fn chroma(mono: &[f32], rate: u32) -> ([f32; 12], Option<u8>) {
    let mut w = [0f32; 12];
    let mut bass = (0f32, None);
    if mono.len() < 256 {
        return (w, None);
    }
    // (at most 2 s of samples, in blocks of ~93 ms)
    let n = mono.len().min(rate as usize * 2);
    let block = ((rate as f32 * 0.093) as usize).max(256);
    for midi in 36..96u32 {
        let f = 440.0 * 2f32.powf((midi as f32 - 69.0) / 12.0);
        let coeff = 2.0 * (2.0 * std::f32::consts::PI * f / rate as f32).cos();
        let mut mag = 0.0;
        let mut at = 0;
        while at + block <= n {
            let (mut s1, mut s2) = (0f32, 0f32);
            for &x in &mono[at..at + block] {
                let s0 = x + coeff * s1 - s2;
                s2 = s1;
                s1 = s0;
            }
            mag += (s1 * s1 + s2 * s2 - coeff * s1 * s2).max(0.0).sqrt();
            at += block * 2;
        }
        w[(midi % 12) as usize] += mag;
        if midi < 52 && mag > bass.0 {
            bass = (mag, Some((midi % 12) as u8));
        }
    }
    // (the weakest classes are noise: only what stands out counts)
    let mx = w.iter().cloned().fold(0f32, f32::max);
    for x in w.iter_mut() {
        *x = if *x < mx * 0.35 { 0.0 } else { *x };
    }
    (w, bass.1)
}

/// The selected regions' chords, analysed: (track, region) → chords one a bar.
fn analyse(app: &mut App, t: usize, r: usize) -> Option<Vec<Chord>> {
    let bar = app.bar_ticks().max(1);
    let rg = app.project.as_ref()?.tracks.get(t)?.regions.get(r)?.clone();
    let bars = rg.length.div_ceil(bar).max(1);
    if rg.audio.is_none() {
        let v = midi_chords(&rg.notes, rg.start, bar, bars);
        return (!v.is_empty()).then_some(v);
    }
    let file = rg.audio.as_ref()?.file.clone();
    crate::regiontrim::ensure_loaded(app, t, r)?;
    let x = crate::audioedit::extras(app, t, r);
    let l = crate::audioedit::loaded_ref(app, &file)?;
    let (rate, c) = (l.audio.rate, l.audio.channels.max(1));
    let mut out: Vec<Chord> = Vec::new();
    for b in 0..bars {
        let s0 = app.seconds_at((rg.start + b * bar) as f64) - app.seconds_at(rg.start as f64);
        let s1 = app.seconds_at((rg.start + (b + 1) * bar).min(rg.start + rg.length) as f64) - app.seconds_at(rg.start as f64);
        let (f0, f1) = (x.offset + (s0 * rate as f64) as usize, (x.offset + (s1 * rate as f64) as usize).min(l.audio.frames()));
        let mono: Vec<f32> = (f0..f1.max(f0)).map(|f| (0..c).map(|ch| l.audio.data[f * c + ch]).sum::<f32>() / c as f32).collect();
        let (w, bass) = chroma(&mono, rate);
        match best_chord(&w, bass) {
            Some(ch) => out.push(ch),
            None => {
                if let Some(&p) = out.last() {
                    out.push(p);
                }
            }
        }
    }
    (!out.is_empty()).then_some(out)
}

fn text_of(chords: &[Chord]) -> String {
    chords.iter().map(|c| c.name()).collect::<Vec<_>>().join(" ")
}

/// The region chords a region has (analysed now when it has none and `analyse_missing`).
fn chords_of(app: &mut App, t: usize, r: usize, analyse_missing: bool) -> Option<String> {
    if let Some((_, s)) = app.spx.region_chords.get(&(t, r)).filter(|x| !x.1.trim().is_empty()) {
        return Some(s.clone());
    }
    if !analyse_missing {
        return None;
    }
    let v = analyse(app, t, r)?;
    let s = text_of(&v);
    app.spx.region_chords.insert((t, r), (false, s.clone()));
    Some(s)
}

/// Writes region chords onto the Chord track: a chord group per region, the Chord track's chords
/// under it replaced.
fn apply_to_chord_track(app: &mut App, regions: &[(usize, usize, String)]) -> bool {
    apply_within(app, regions, None)
}

/// The spans a region's chords cover (start, length, names from there, one a bar); with `clip`
/// (the cycle area) only the bars under it.
pub fn spans_within(rg: (u32, u32), names: &[String], bar: u32, clip: Option<(u32, u32)>) -> Option<(u32, u32, Vec<String>)> {
    let (start, len) = rg;
    let Some((a, b)) = clip else { return Some((start, len, names.to_vec())) };
    let a = a.max(start);
    let b = b.min(start + len);
    if b <= a || names.is_empty() {
        return None;
    }
    // (whole bars of the region from the first under the cycle)
    let k0 = (a - start) / bar;
    let a = start + k0 * bar;
    let n = names.len();
    let rot: Vec<String> = (0..n).map(|i| names[(k0 as usize + i) % n].clone()).collect();
    Some((a, b - a, rot))
}

fn apply_within(app: &mut App, regions: &[(usize, usize, String)], clip: Option<(u32, u32)>) -> bool {
    let bar = app.bar_ticks().max(1);
    let spans: Vec<(u32, u32, Vec<String>)> = regions
        .iter()
        .filter_map(|(t, r, text)| {
            let rg = app.project.as_ref()?.tracks.get(*t)?.regions.get(*r)?;
            let names: Vec<String> = text.split_whitespace().map(str::to_string).collect();
            spans_within((rg.start, rg.length), &names, bar, clip)
        })
        .collect();
    if spans.is_empty() {
        return false;
    }
    crate::chordtrk::edit(app, "Apply Region Chords to Chord Track", |c| {
        for (start, len, names) in &spans {
            c.carve(*start, start + len);
            let mut sel = BTreeSet::new();
            let n = names.len().max(1) as u32;
            // the region's chords repeat over it (one a bar)
            let mut k = 0u32;
            while k * bar < *len && !names.is_empty() {
                let name = &names[(k % n) as usize];
                let l = bar.min(len - k * bar);
                sel.insert(c.insert(start + k * bar, l, name));
                k += 1;
            }
            // (the indexes after the inserts)
            let sel: BTreeSet<usize> = c.chords.iter().enumerate().filter(|(_, x)| x.0 >= *start && x.0 < start + len).map(|(i, _)| i).collect();
            c.group(&sel);
        }
    });
    true
}

thread_local! {
    /// The Chord track's lane this frame (chordtrk::lane), for region drops.
    static LANE: std::cell::Cell<Option<egui::Rect>> = const { std::cell::Cell::new(None) };
}

pub fn chord_lane(r: Option<egui::Rect>) {
    LANE.with(|l| l.set(r));
}

pub fn over_chord_lane(pp: egui::Pos2) -> bool {
    LANE.with(|l| l.get()).is_some_and(|l| l.contains(pp))
}

/// An audio or MIDI region dropped on the Chord track (tracks.rs, after it is put back where it
/// was): Chord ID analyses its chords and adds them to the Chord track (with Cycle on, only
/// the chords under the cycle area).
pub fn region_dropped(app: &mut App, pp: egui::Pos2, t: usize, r: usize) -> bool {
    if !LANE.with(|l| l.get()).is_some_and(|l| l.contains(pp)) {
        return false;
    }
    // (several selected regions dragged together: a chord group per region)
    let sel = app.region_selection();
    let list: Vec<(usize, usize)> = if sel.contains(&(t, r)) { sel } else { vec![(t, r)] };
    let mut v = Vec::new();
    for (t, r) in list {
        if let Some(text) = chords_of(app, t, r, true) {
            v.push((t, r, text));
        }
    }
    if v.is_empty() {
        app.tell("No chords found in the region");
        return true;
    }
    let clip = app.cycle_on().then_some(app.cycle);
    if !apply_within(app, &v, clip) {
        app.tell("No chords under the cycle area");
    }
    true
}

pub fn command(app: &mut App, name: &str) -> bool {
    let sel = app.region_selection();
    match name {
        "Analyze Chords" => {
            let mut done = 0;
            app.checkpoint("Analyze Chords");
            for &(t, r) in &sel {
                if let Some(v) = analyse(app, t, r) {
                    let follows = app.spx.region_chords.get(&(t, r)).is_some_and(|x| x.0);
                    app.spx.region_chords.insert((t, r), (follows, text_of(&v)));
                    done += 1;
                }
            }
            if done == 0 {
                app.tell("No chords found in the selected regions");
                return true;
            }
            crate::players::regenerate_all(app);
            app.dirty = true;
            app.tell(format!("Chords analysed in {done} region{}", if done == 1 { "" } else { "s" }));
            true
        }
        "Apply Region Chords to Chord Track" => {
            let mut v = Vec::new();
            for &(t, r) in &sel {
                if let Some(s) = chords_of(app, t, r, true) {
                    v.push((t, r, s));
                }
            }
            if v.is_empty() {
                return false;
            }
            apply_to_chord_track(app, &v)
        }
        "Apply Chords from Chord Track" => {
            // the Chord track's chords under each region become its region chords
            let bar = app.bar_ticks().max(1);
            let chords = crate::players::chords(app, crate::projend::end(app));
            if chords.is_empty() || sel.is_empty() {
                return false;
            }
            app.checkpoint("Apply Chords from Chord Track");
            for &(t, r) in &sel {
                let Some(rg) = app.project.as_ref().and_then(|p| p.tracks.get(t)?.regions.get(r)).cloned() else { continue };
                let bars = rg.length.div_ceil(bar).max(1);
                let names: Vec<String> = (0..bars)
                    .filter_map(|b| chords.iter().rev().find(|c| c.pos <= rg.start + b * bar).map(|c| c.chord.name()))
                    .collect();
                if !names.is_empty() {
                    app.spx.region_chords.insert((t, r), (true, names.join(" ")));
                }
            }
            crate::players::regenerate_all(app);
            true
        }
        "Copy All Region Chords" => crate::spx::command(app, "Copy Region Chords"),
        "Paste All Region Chords" => crate::spx::command(app, "Paste Region Chords"),
        "Delete All Region Chords" => crate::spx::command(app, "Delete Region Chords"),
        "Default Chord Progression for New Regions" => {
            app.spx.tonic_only = !app.spx.tonic_only;
            true
        }
        // (with regions selected and no Chord track chords: the regions' chords)
        "Analyze Key Signature" => match sel.first() {
            Some(&(t, r)) => region_key(app, t, r),
            None => false,
        },
        _ => false,
    }
}

/// Analyze Key Signature on a region's chords: the key they fit, set where the region starts
/// (the project key when it starts in the first bar).
pub fn region_key(app: &mut App, t: usize, r: usize) -> bool {
    let bar = app.bar_ticks().max(1);
    let Some(text) = chords_of(app, t, r, true) else { return false };
    let Some(start) = app.project.as_ref().and_then(|p| p.tracks.get(t)?.regions.get(r)).map(|x| x.start) else { return false };
    let chords: Vec<(u32, u32, String)> = text.split_whitespace().enumerate().map(|(i, n)| (start + i as u32 * bar, bar, n.to_string())).collect();
    let Some(key) = crate::chordtrk::analyze_key(&chords) else { return false };
    app.checkpoint("Analyze Key Signature");
    if let Some(p) = app.project.as_mut() {
        lg_core::timeline::set_key(p, start / bar, &key);
    }
    app.after_edit();
    app.tell(format!("Key Signature: {key}"));
    true
}

pub fn checked(app: &App, label: &str) -> Option<bool> {
    match label {
        "Default Chord Progression for New Regions" => Some(!app.spx.tonic_only),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use lg_core::events::Note;

    fn n(pitch: u8, pos: u32, len: u32) -> Note {
        Note { channel: 0, pitch, velocity: 100, pos, len, muted: false }
    }

    #[test]
    fn midi_chords_per_bar() {
        let bar = 3840;
        // C E G, then A C E, then an empty bar, then G B D F
        let mut v = vec![n(48, 0, bar), n(64, 0, bar), n(67, 0, bar)];
        v.extend([n(57, bar, bar), n(60, bar, bar), n(64, bar, bar)]);
        v.extend([n(43, 3 * bar, bar), n(59, 3 * bar, bar), n(62, 3 * bar, bar), n(65, 3 * bar, bar)]);
        let c = midi_chords(&v, 0, bar, 4);
        assert_eq!(text_of(&c), "C Am Am G7");
    }

    #[test]
    fn audio_chroma_finds_a_triad() {
        let rate = 48_000;
        // A minor: A3 C4 E4
        let mono: Vec<f32> = (0..rate).map(|k| {
            let t = k as f32 / rate as f32;
            [220.0f32, 261.63, 329.63].iter().map(|f| (2.0 * std::f32::consts::PI * f * t).sin() * 0.3).sum()
        }).collect();
        let (w, bass) = chroma(&mono, rate as u32);
        assert_eq!(best_chord(&w, bass).map(|c| c.name()).as_deref(), Some("Am"));
        assert!(best_chord(&[0.0; 12], None).is_none());
    }

    #[test]
    fn region_chords_go_to_the_chord_track_as_a_group() {
        let mut app = crate::tm::test_app();
        let (t, r) = app.project.as_ref().unwrap().tracks.iter().enumerate().find_map(|(t, tr)| tr.regions.iter().position(|x| x.audio.is_none() && x.length >= 3840).map(|r| (t, r))).unwrap();
        let (start, len) = { let rg = &app.project.as_ref().unwrap().tracks[t].regions[r]; (rg.start, rg.length) };
        app.select_regions(vec![(t, r)]);
        app.spx.region_chords.insert((t, r), (true, "F G".into()));
        assert!(command(&mut app, "Apply Region Chords to Chord Track"));
        let g = &app.project.as_ref().unwrap().global;
        assert!(g.chord_groups.iter().any(|&(s, l)| s == start && s + l <= start + len), "{:?}", g.chord_groups);
        assert!(g.chords.iter().any(|c| c.0 == start && c.2 == "F"));
        // the toggle
        let before = checked(&app, "Default Chord Progression for New Regions");
        assert!(command(&mut app, "Default Chord Progression for New Regions"));
        assert_ne!(checked(&app, "Default Chord Progression for New Regions"), before);
    }
}

#[cfg(test)]
mod drop_tests {
    #[test]
    fn only_bars_under_the_cycle_area() {
        let names: Vec<String> = ["C", "F", "G", "Am"].iter().map(|s| s.to_string()).collect();
        let (a, l, n) = super::spans_within((0, 7680), &names, 1920, Some((1920, 5760))).unwrap();
        assert_eq!((a, l), (1920, 3840));
        assert_eq!(n[0], "F");
        assert!(super::spans_within((0, 1920), &names, 1920, Some((3840, 5760))).is_none());
        assert_eq!(super::spans_within((0, 1920), &names, 1920, None).unwrap().1, 1920);
    }
}
