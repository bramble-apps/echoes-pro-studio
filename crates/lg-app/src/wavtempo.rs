//! Tempo information kept inside a WAVE file (an `lgbm` chunk holding the beat map), so Smart
//! Tempo analysis and edits are stored in the audio file and travel with copies of it:
//! Edit > Tempo > Write Project Tempo to Audio File, Remove Tempo Information from Audio File,
//! Apply Region Tempo reading it back, and the Smart Tempo Editor's edits written on save.

use std::path::Path;

use lg_audio::tempo::BeatMap;

use crate::app::App;

pub const COMMANDS: &[&str] = &["Write Project Tempo to Audio File", "Write Project Tempo to Audio Files"];

const ID: &[u8; 4] = b"lgbm";

pub fn encode(m: &BeatMap) -> Vec<u8> {
    let mut v = Vec::with_capacity(16 + m.beats.len() * 8);
    v.extend_from_slice(&[1, m.beats_per_bar, m.beat_unit, m.variable as u8]);
    v.extend_from_slice(&(m.downbeat as u32).to_le_bytes());
    v.extend_from_slice(&(m.beats.len() as u32).to_le_bytes());
    for b in &m.beats {
        v.extend_from_slice(&b.to_le_bytes());
    }
    v
}

pub fn decode(b: &[u8]) -> Option<BeatMap> {
    if b.len() < 12 || b[0] != 1 {
        return None;
    }
    let n = u32::from_le_bytes(b[8..12].try_into().ok()?) as usize;
    if b.len() < 12 + n * 8 || n == 0 {
        return None;
    }
    let beats: Vec<f64> = (0..n).map(|i| f64::from_le_bytes(b[12 + i * 8..20 + i * 8].try_into().unwrap())).collect();
    let mut m = BeatMap::constant(120.0, 0.0, 1.0, b[1]);
    m.beats = beats;
    m.beat_unit = b[2];
    m.variable = b[3] != 0;
    m.downbeat = (u32::from_le_bytes(b[4..8].try_into().ok()?) as usize).min(n - 1);
    Some(m)
}

/// The chunks of a RIFF/WAVE file: (id, body).
fn chunks(bytes: &[u8]) -> Option<Vec<([u8; 4], Vec<u8>)>> {
    if bytes.len() < 12 || &bytes[0..4] != b"RIFF" || &bytes[8..12] != b"WAVE" {
        return None;
    }
    let mut out = Vec::new();
    let mut i = 12;
    while i + 8 <= bytes.len() {
        let id: [u8; 4] = bytes[i..i + 4].try_into().ok()?;
        let len = u32::from_le_bytes(bytes[i + 4..i + 8].try_into().ok()?) as usize;
        let end = (i + 8 + len).min(bytes.len());
        out.push((id, bytes[i + 8..end].to_vec()));
        i += 8 + len + (len & 1);
    }
    Some(out)
}

fn build(chunks: &[([u8; 4], Vec<u8>)]) -> Vec<u8> {
    let mut body = Vec::new();
    for (id, b) in chunks {
        body.extend_from_slice(id);
        body.extend_from_slice(&(b.len() as u32).to_le_bytes());
        body.extend_from_slice(b);
        if b.len() & 1 == 1 {
            body.push(0);
        }
    }
    let mut v = b"RIFF".to_vec();
    v.extend_from_slice(&(body.len() as u32 + 4).to_le_bytes());
    v.extend_from_slice(b"WAVE");
    v.extend(body);
    v
}

/// The file's bytes with the beat map chunk set (`Some`) or removed (`None`).
pub fn with_map(bytes: &[u8], map: Option<&BeatMap>) -> Option<Vec<u8>> {
    let mut c = chunks(bytes)?;
    c.retain(|x| &x.0 != ID);
    if let Some(m) = map {
        c.push((*ID, encode(m)));
    }
    Some(build(&c))
}

pub fn read(path: &Path) -> Option<BeatMap> {
    // (a MIDI region's editor key: its analysis is in the project, stmidi.rs)
    if crate::stmidi::is_key(path) {
        return None;
    }
    let bytes = std::fs::read(path).ok()?;
    chunks(&bytes)?.into_iter().find(|c| &c.0 == ID).and_then(|c| decode(&c.1))
}

fn write_bytes(path: &Path, bytes: &[u8]) -> bool {
    let tmp = path.with_extension("wav.tmp");
    std::fs::write(&tmp, bytes).is_ok() && std::fs::rename(&tmp, path).is_ok()
}

/// Stores (or with None removes) the beat map in a WAVE file. False for other formats.
pub fn write(path: &Path, map: Option<&BeatMap>) -> bool {
    if crate::stmidi::is_key(path) {
        return false;
    }
    let Ok(bytes) = std::fs::read(path) else { return false };
    let Some(out) = with_map(&bytes, map) else { return false };
    write_bytes(path, &out)
}

/// Save: the Smart Tempo Editor's edited analyses go into their files.
pub fn save_edits(app: &App) -> usize {
    app.audio_edit.st.maps.iter().filter(|(_, a)| a.map != a.original).filter(|(f, a)| read(f).as_ref() != Some(&a.map) && write(f, Some(&a.map))).count()
}

/// The project tempo over region (`t`, `r`) as a beat map of its file (file seconds).
pub fn project_tempo_map(app: &App, t: usize, r: usize) -> Option<BeatMap> {
    let rt = crate::smarttempo::region_time(app, t, r)?;
    let p = app.project.as_ref()?;
    let sig = p.signature;
    let beat_t = lg_core::events::PPQ as f64 * 4.0 / sig.1.max(1) as f64;
    let rg = p.tracks.get(t)?.regions.get(r)?;
    let mut beats = Vec::new();
    // beats from the bar line at or before the region start, so the downbeat is on a bar
    let bar_ticks = lg_core::project::bar_ticks(sig) as f64;
    let first = (rg.start as f64 / bar_ticks).floor() * bar_ticks;
    let mut tick = first;
    let mut skipped = 0usize;
    while tick <= (rg.start + rg.length) as f64 + beat_t {
        let sec = app.seconds_at(tick) - rt.start_sec + rt.offset_sec;
        if sec >= 0.0 {
            beats.push(sec);
        } else {
            skipped += 1;
        }
        tick += beat_t;
    }
    let bpb = sig.0.max(1) as usize;
    let downbeat = (bpb - skipped % bpb) % bpb;
    if beats.len() < 2 {
        return None;
    }
    let mut m = BeatMap::constant(120.0, 0.0, 1.0, sig.0);
    m.beats = beats;
    m.beat_unit = sig.1;
    m.variable = p.tempo_map.len() > 1;
    m.downbeat = downbeat.min(m.beats.len() - 1);
    Some(m)
}

/// The project tempo from tick `start` to `end` as a beat map of a file starting at `start`
/// (a bounce: file second 0 is `start`).
pub fn project_tempo_over(app: &App, start: u32, end: u32) -> Option<BeatMap> {
    let p = app.project.as_ref()?;
    let sig = p.signature;
    let beat_t = lg_core::events::PPQ as f64 * 4.0 / sig.1.max(1) as f64;
    let s0 = app.seconds_at(start as f64);
    let bar_ticks = lg_core::project::bar_ticks(sig) as f64;
    let first = (start as f64 / bar_ticks).ceil() * bar_ticks;
    // (beats from the first bar line in the range; before it the file has no beats)
    let mut beats = Vec::new();
    let mut tick = first;
    while tick <= end as f64 + beat_t {
        beats.push(app.seconds_at(tick) - s0);
        tick += beat_t;
    }
    if beats.len() < 2 {
        return None;
    }
    let mut m = BeatMap::constant(120.0, 0.0, 1.0, sig.0);
    m.beats = beats;
    m.beat_unit = sig.1;
    m.variable = p.tempo_map.len() > 1;
    m.downbeat = 0;
    Some(m)
}

pub fn command(app: &mut App, name: &str) -> bool {
    if !COMMANDS.contains(&name) {
        return false;
    }
    let mut targets = app.selected_regions.clone();
    if targets.is_empty() {
        targets.extend(app.selected_region);
    }
    let mut n = 0;
    for (t, r) in targets {
        let Some(rt) = crate::smarttempo::region_time(app, t, r) else { continue };
        if let Some(m) = project_tempo_map(app, t, r) {
            if write(&rt.file, Some(&m)) {
                n += 1;
            }
        }
    }
    app.tell(&format!("Project tempo written to {n} audio file(s)"));
    n > 0
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wav() -> Vec<u8> {
        build(&[(*b"fmt ", vec![1, 0, 1, 0, 0x80, 0xbb, 0, 0, 0, 0x77, 1, 0, 2, 0, 16, 0]), (*b"data", vec![0, 0, 1, 0, 2, 0, 3])])
    }

    #[test]
    fn a_beat_map_is_stored_in_and_removed_from_a_wave_file() {
        let m = BeatMap::constant(90.0, 0.2, 5.0, 3);
        let with = with_map(&wav(), Some(&m)).unwrap();
        let back = chunks(&with).unwrap().into_iter().find(|c| &c.0 == ID).and_then(|c| decode(&c.1)).unwrap();
        assert_eq!(back, m);
        // storing again replaces; removing strips; the audio chunks stay
        let again = with_map(&with, Some(&m)).unwrap();
        assert_eq!(again.len(), with.len());
        let without = with_map(&with, None).unwrap();
        assert_eq!(without, wav());
        assert!(chunks(&with).unwrap().iter().any(|c| &c.0 == b"data" && c.1.len() == 7));
    }

    #[test]
    fn files_on_disk_carry_their_tempo() {
        let dir = std::env::temp_dir().join(format!("lgbm-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let f = dir.join("a.wav");
        std::fs::write(&f, wav()).unwrap();
        assert!(read(&f).is_none());
        let m = BeatMap::constant(100.0, 0.0, 3.0, 4);
        assert!(write(&f, Some(&m)));
        assert_eq!(read(&f), Some(m));
        assert!(write(&f, None));
        assert!(read(&f).is_none());
        std::fs::remove_dir_all(&dir).ok();
    }
}
