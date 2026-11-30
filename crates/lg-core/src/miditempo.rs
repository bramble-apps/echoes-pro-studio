//! Smart Tempo for MIDI regions, as Logic's: Analyze Tempo finds the tempo a region was played
//! at from its notes' onsets (heard at the project tempo); the result and the notes' original
//! positions are kept with the region (so Analyze Tempo again works from the first recording /
//! analysis), and Apply Region Tempo to Project Tempo makes the project follow it: the project
//! tempo becomes the region's, the notes keep their time, so its beats fall on the bar grid.

use crate::events::{Note, PPQ};

/// A MIDI region's Smart Tempo analysis: the tempo found and the notes' original positions
/// (ticks from the region's start) at the first analysis, and the Smart Tempo Editor's beat
/// markers (ticks from the region's start, so they follow the project tempo as the notes do),
/// with the downbeat, the signature and Constant / Variable.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MidiTempo {
    pub bpm: f64,
    pub original: Vec<u32>,
    /// The project tempo the original positions were heard at (0: not known, the current one).
    pub rec_bpm: f64,
    /// The beat markers (ticks from the region's start; empty: not placed yet).
    pub beats: Vec<f64>,
    /// The beat (index into `beats`) that is bar 1, beat 1.
    pub downbeat: usize,
    /// Beats in a bar and the beat's note value ((0, 0): 4/4).
    pub sig: (u8, u8),
    pub variable: bool,
}

impl MidiTempo {
    /// The signature, 4/4 when not set.
    pub fn signature(&self) -> (u8, u8) {
        if self.sig.0 == 0 || self.sig.1 == 0 {
            (4, 4)
        } else {
            self.sig
        }
    }
}

/// The tempo (BPM, 60..200) that onsets `secs` (seconds) are played at: the beat period whose
/// pulse they line up with best (each onset's phase on the beat, summed).
pub fn estimate(secs: &[f64]) -> Option<f64> {
    if secs.len() < 4 {
        return None;
    }
    let score = |bpm: f64| {
        let period = 60.0 / bpm;
        let (mut c, mut s) = (0.0f64, 0.0f64);
        for t in secs {
            let a = std::f64::consts::TAU * t / period;
            c += a.cos();
            s += a.sin();
        }
        (c * c + s * s).sqrt() / secs.len() as f64
    };
    let mut best: Option<(f64, f64)> = None;
    let mut bpm = 60.0;
    while bpm <= 200.0 {
        let sc = score(bpm);
        if best.is_none_or(|b| sc > b.1 + 1e-9) {
            best = Some((bpm, sc));
        }
        bpm += 0.25;
    }
    let (mut b, sc) = best?;
    // (a pulse twice as fast fits every onset of the slower one, subdivisions included: the
    // tempo is taken in the 70–140 BPM octave when the pulse there still fits)
    while b >= 140.0 && score(b / 2.0) >= 0.4 * sc {
        b /= 2.0;
    }
    while b < 70.0 && b * 2.0 <= 200.0 && score(b * 2.0) >= 0.4 * sc {
        b *= 2.0;
    }
    Some(b)
}

/// Seconds at a constant tempo.
fn secs(ticks: u32, bpm: f64) -> f64 {
    ticks as f64 / PPQ as f64 * 60.0 / bpm
}

/// Analyze Tempo on a region's notes (positions in song ticks; `start` the region's start),
/// heard at the project tempo `project_bpm`. `prior`: an earlier analysis, whose original note
/// positions are used again (Logic's: Analyze Tempo works from the first recording).
pub fn analyze(notes: &[Note], start: u32, project_bpm: f64, prior: Option<&MidiTempo>) -> Option<MidiTempo> {
    let original: Vec<u32> = match prior {
        Some(m) if !m.original.is_empty() => m.original.clone(),
        _ => {
            let mut v: Vec<u32> = notes.iter().map(|n| n.pos.saturating_sub(start)).collect();
            v.sort_unstable();
            v.dedup();
            v
        }
    };
    let heard = prior.map_or(0.0, |m| m.rec_bpm);
    let heard = if heard > 0.0 { heard } else { project_bpm };
    let s: Vec<f64> = original.iter().map(|&t| secs(t, heard)).collect();
    Some(MidiTempo { bpm: estimate(&s)?, original, rec_bpm: heard, ..Default::default() })
}

/// The notes' onsets for the analysis: (seconds from the region's start, the loudest velocity
/// there), from the original positions heard at `rec_bpm`.
pub fn onsets(notes: &[Note], start: u32, m: &MidiTempo) -> Vec<(f64, u8)> {
    let heard = if m.rec_bpm > 0.0 { m.rec_bpm } else { 120.0 };
    let mut v: Vec<(f64, u8)> = m.original.iter().map(|&t| (secs(t, heard), 0u8)).collect();
    for n in notes {
        let rel = n.pos.saturating_sub(start);
        if let Some(k) = m.original.iter().position(|&o| o == rel) {
            v[k].1 = v[k].1.max(n.velocity);
        }
    }
    for x in &mut v {
        if x.1 == 0 {
            x.1 = 80;
        }
    }
    v
}

/// The phase (seconds, 0..period) of the beat grid at `bpm` that onsets (seconds, velocity)
/// line up with best (their weighted circular mean on the beat).
pub fn phase(onsets: &[(f64, u8)], bpm: f64) -> f64 {
    let period = 60.0 / bpm.max(1.0);
    let (mut c, mut s) = (0.0f64, 0.0f64);
    for &(t, v) in onsets {
        let a = std::f64::consts::TAU * t / period;
        c += a.cos() * v as f64;
        s += a.sin() * v as f64;
    }
    let ang = s.atan2(c).rem_euclid(std::f64::consts::TAU);
    ang / std::f64::consts::TAU * period
}

/// Apply Region Tempo to Project Tempo: the notes' new positions (song ticks) at tempo `bpm`
/// so each sounds when it did at `project_bpm` (the region's start stays).
pub fn retime(notes: &mut [Note], start: u32, project_bpm: f64, bpm: f64) {
    for n in notes {
        let rel = n.pos.saturating_sub(start);
        let t = secs(rel, project_bpm);
        n.pos = start + (t * bpm / 60.0 * PPQ as f64).round() as u32;
        let l = secs(n.len, project_bpm);
        n.len = ((l * bpm / 60.0 * PPQ as f64).round() as u32).max(1);
    }
}

/// The sidecar line of a region's analysis (`t`, `r`, its start), and back.
pub fn line(t: usize, r: usize, start: u32, m: &MidiTempo) -> String {
    let pos: Vec<String> = m.original.iter().map(|x| x.to_string()).collect();
    let beats: Vec<String> = m.beats.iter().map(|x| format!("{:.3}", x)).collect();
    format!("mst\t{t}\t{r}\t{start}\t{}\t{}\t{}\t{}\t{}\t{}/{}\t{}\n", m.bpm, pos.join(","), m.rec_bpm, beats.join(","), m.downbeat, m.sig.0, m.sig.1, u8::from(m.variable))
}

pub fn parse(l: &str) -> Option<(usize, usize, u32, MidiTempo)> {
    let w: Vec<&str> = l.split('\t').collect();
    if w.first() != Some(&"mst") || w.len() < 6 {
        return None;
    }
    let original = w[5].split(',').filter_map(|x| x.trim().parse().ok()).collect();
    let mut m = MidiTempo { bpm: w[4].parse().ok()?, original, ..Default::default() };
    // (the editor's fields, from 2026-11-23 on)
    if w.len() >= 11 {
        m.rec_bpm = w[6].parse().unwrap_or(0.0);
        m.beats = w[7].split(',').filter_map(|x| x.trim().parse().ok()).collect();
        m.downbeat = w[8].parse().unwrap_or(0);
        let mut sg = w[9].split('/').filter_map(|x| x.parse::<u8>().ok());
        m.sig = (sg.next().unwrap_or(0), sg.next().unwrap_or(0));
        m.variable = w[10] == "1";
    }
    Some((w[1].parse().ok()?, w[2].parse().ok()?, w[3].parse().ok()?, m))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn played(bpm: f64, beats: usize, project: f64) -> Vec<Note> {
        // a note on every beat (and some eighths) played at `bpm`, recorded at the project tempo
        let mut v = Vec::new();
        for k in 0..beats {
            let t = k as f64 * 60.0 / bpm;
            v.push(Note { channel: 0, pitch: 60, velocity: 100, pos: (t * project / 60.0 * PPQ as f64).round() as u32, len: 100, muted: false });
            if k % 3 == 1 {
                let t2 = t + 30.0 / bpm;
                v.push(Note { channel: 0, pitch: 64, velocity: 80, pos: (t2 * project / 60.0 * PPQ as f64).round() as u32, len: 50, muted: false });
            }
        }
        v
    }

    #[test]
    fn midi_region_tempo_is_found_and_applied() {
        let notes = played(96.0, 32, 120.0);
        let m = analyze(&notes, 0, 120.0, None).unwrap();
        assert!((m.bpm - 96.0).abs() < 1.0, "{}", m.bpm);
        // again: from the original positions, even after the notes were moved
        let mut moved = notes.clone();
        for n in &mut moved {
            n.pos += 480;
        }
        let again = analyze(&moved, 0, 120.0, Some(&m)).unwrap();
        assert_eq!(again.original, m.original);
        // applied: at 96 BPM each beat's note lands on a beat
        let mut n2 = notes.clone();
        retime(&mut n2, 0, 120.0, 96.0);
        assert!(n2.iter().filter(|n| n.pitch == 60).all(|n| n.pos % PPQ <= 2 || n.pos % PPQ >= PPQ - 2));
        let (t, r, s, back) = parse(line(2, 1, 3840, &m).trim_end()).unwrap();
        assert_eq!((t, r, s, back), (2, 1, 3840, m.clone()));
        // the editor's beats, downbeat, signature and mode come back too
        let mut ed = m.clone();
        ed.beats = vec![0.0, 1200.5, 2400.0];
        ed.downbeat = 1;
        ed.sig = (3, 4);
        ed.variable = true;
        assert_eq!(parse(line(0, 0, 0, &ed).trim_end()).unwrap().3, ed);
        // an older line (bpm and positions only) still reads
        let old = parse("mst\t0\t0\t0\t96\t0,480").unwrap().3;
        assert_eq!((old.bpm, old.original.clone(), old.signature()), (96.0, vec![0, 480], (4, 4)));
        // the grid's phase: onsets a quarter beat late
        let on: Vec<(f64, u8)> = (0..8).map(|k| (0.125 + k as f64 * 0.5, 100)).collect();
        assert!((phase(&on, 120.0) - 0.125).abs() < 1e-6);
    }
}
