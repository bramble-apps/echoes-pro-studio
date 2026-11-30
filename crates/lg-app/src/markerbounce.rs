//! Marker List in audio files: a recording or a bounce (WAV) keeps the project's current markers
//! that fall inside it as `cue ` points with `LIST adtl` labels (lg-core markers), so the file
//! carries the Marker List when it is imported again (Marker List ▸ Import Markers from Audio File).

use crate::app::App;
use std::path::Path;

/// The markers from `from` up to `to` (ticks) as (sample frame in the file, name).
pub fn capture(app: &App, from: f64, to: f64) -> Vec<(u32, String)> {
    let rate = crate::audio::rate() as f64;
    let t0 = app.seconds_at(from);
    app.markers.iter().filter(|m| (m.0 as f64) >= from && (m.0 as f64) < to).map(|m| (((app.seconds_at(m.0 as f64) - t0) * rate).round().max(0.0) as u32, m.1.clone())).collect()
}

/// Writes the markers into a WAV file; false for other file types, no markers or a failure.
pub fn stamp(path: &Path, marks: &[(u32, String)]) -> bool {
    if marks.is_empty() || !path.extension().is_some_and(|e| e.eq_ignore_ascii_case("wav")) {
        return false;
    }
    let Ok(bytes) = std::fs::read(path) else { return false };
    let Some(out) = lg_core::markers::with_wav_markers(&bytes, marks) else { return false };
    std::fs::write(path, out).is_ok()
}

/// A bounce's files (the markers inside the bounced range).
pub fn stamp_all(files: &[std::path::PathBuf], marks: &[(u32, String)]) -> usize {
    files.iter().filter(|f| stamp(f, marks)).count()
}

/// A finished recording file that began at tick `start` and ran `secs` seconds.
pub fn stamp_recording(app: &App, path: &Path, start: f64, secs: f64) {
    let end = crate::smarttempo::tick_at(app, app.seconds_at(start) + secs);
    stamp(path, &capture(app, start, end));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_bounced_wav_carries_the_marker_list() {
        let d = std::env::temp_dir().join(format!("lg-mkbounce-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let f = d.join("b.wav");
        let mut a = lg_audio::AudioFile::new(crate::audio::rate(), 2, vec![0.1; 4000]);
        a.bits = 24;
        a.write(&f).unwrap();
        assert!(!stamp(&f, &[]), "no markers: nothing written");
        assert!(stamp(&f, &[(0, "Verse".into()), (1000, "Chorus".into())]));
        let got = lg_core::markers::wav_markers(&std::fs::read(&f).unwrap());
        assert_eq!(got, vec![(0, "Verse".to_string()), (1000, "Chorus".to_string())]);
        // the audio is still readable
        assert!(lg_audio::AudioFile::read(&f).is_ok());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn capture_takes_the_markers_inside_the_range_relative_to_its_start() {
        let mut app = crate::tm::test_app();
        app.markers = vec![lg_core::markers::Marker::new(0, "A"), lg_core::markers::Marker::new(1920, "B"), lg_core::markers::Marker::new(9600, "C")];
        let m = capture(&app, 1920.0, 9600.0);
        assert_eq!(m.len(), 1);
        assert_eq!((m[0].0, m[0].1.as_str()), (0, "B"));
    }
}
