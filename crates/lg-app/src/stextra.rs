//! Smart Tempo Editor extras: the Cycle button (the cycle becomes the selected beats, or the
//! whole file when nothing is selected), the metronome / audio balance slider, Option-drag to
//! zoom in on a stretch and Option-click to zoom out, and the Is a Loop button (the file is
//! made a loop: whole bars at one constant tempo, downbeat at its start).

use std::path::Path;

use crate::app::App;
use crate::smarttempo::RegionTime;

pub const COMMANDS: &[&str] = &[];

/// The slider's two gains (audio, click) from its position 0..1: centre is both at full,
/// moving right lowers the click, moving left lowers the audio.
pub fn balance_gains(b: f32) -> (f32, f32) {
    let b = b.clamp(0.0, 1.0);
    ((b * 2.0).min(1.0), ((1.0 - b) * 2.0).min(1.0))
}

/// The click's gain from the Smart Tempo Editor's balance slider (1.0 at centre or left of it).
static CLICK_TRIM: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0x3f80_0000);

pub fn set_click_trim(g: f32) {
    CLICK_TRIM.store(g.clamp(0.0, 1.0).to_bits(), std::sync::atomic::Ordering::Relaxed);
}

/// Read by the audio thread for the metronome click's level.
pub fn click_trim() -> f32 {
    f32::from_bits(CLICK_TRIM.load(std::sync::atomic::Ordering::Relaxed))
}

/// Option-drag from `x0` to `x1` (points): the new (view start, seconds per point) so that
/// stretch fills the display `w` points wide.
pub fn zoom_to(view_start: f64, spp: f64, x0: f32, x1: f32, left: f32, w: f64) -> Option<(f64, f64)> {
    let (a, b) = (x0.min(x1), x0.max(x1));
    if (b - a) < 4.0 {
        return None;
    }
    let start = view_start + (a - left) as f64 * spp;
    Some((start.max(0.0), ((b - a) as f64 * spp / w.max(1.0)).max(1e-4)))
}

/// Option-click: zooms out around `at` (points) by a factor of 2.
pub fn zoom_out(view_start: f64, spp: f64, at: f32, left: f32, max_spp: f64) -> (f64, f64) {
    let anchor = view_start + (at - left) as f64 * spp;
    let n = (spp * 2.0).min(max_spp.max(1e-4));
    ((anchor - (at - left) as f64 * n).max(0.0), n)
}

/// The Cycle button: the cycle (ticks) for the selected beats, else the whole file.
pub fn cycle_range(app: &App, file: &Path, rt: &RegionTime, secs: f64) -> Option<(u32, u32)> {
    let a = app.audio_edit.st.maps.get(file)?;
    let (s0, s1) = match app.audio_edit.st.range.or(app.audio_edit.st.selected.map(|k| (k, k))) {
        Some((x, y)) if y > x && y < a.map.beats.len() => (a.map.beats[x], a.map.beats[y]),
        _ => (0.0, secs),
    };
    let t0 = crate::smarttempo::file_to_tick(app, rt, s0).max(0.0).round() as u32;
    let t1 = crate::smarttempo::file_to_tick(app, rt, s1).max(0.0).round() as u32;
    (t1 > t0).then_some((t0, t1))
}

pub fn set_cycle_to_selection(app: &mut App, file: &Path, rt: &RegionTime, secs: f64) -> bool {
    let Some(c) = cycle_range(app, file, rt, secs) else { return false };
    app.set_cycle(c);
    true
}

/// The Is a Loop button: the file's beat map becomes a loop of whole bars (one undo step).
pub fn is_a_loop(app: &mut App, file: &Path, secs: f64) -> bool {
    let Some(a) = app.audio_edit.st.maps.get(file) else { return false };
    let Some(m) = lg_audio::tempo::loop_fit(&a.map, secs, f64::INFINITY) else { return false };
    crate::smarttempo::edit(app, file, |bm| *bm = m)
}

/// The selected beats (`range`, either order) as file seconds: from the first to the last
/// selected beat marker. None without a selection of two or more beats.
pub fn sel_secs(beats: &[f64], range: Option<(usize, usize)>) -> Option<(f64, f64)> {
    let (x, y) = range?;
    let (a, b) = (x.min(y), x.max(y));
    (b > a && b < beats.len()).then(|| (beats[a], beats[b]))
}

/// The Horizontal Zoom slider (0 at the left: zoomed in; 1 at the right: zoomed out). A click
/// beside the knob steps it one notch towards the click; on the knob (within `knob` of it) the
/// value stays, for dragging.
pub fn zoom_click(v: f32, at: f32, knob: f32, notch: f32) -> f32 {
    if (at - v).abs() <= knob {
        v
    } else if at > v {
        (v + notch).min(1.0)
    } else {
        (v - notch).max(0.0)
    }
}

/// Seconds per point for the Horizontal Zoom slider's value `v` (left zoomed in, right out),
/// and back: `min_spp` .. `min_spp` × 200.
pub fn zoom_spp(v: f32, min_spp: f64) -> f64 {
    min_spp * 200f64.powf(v.clamp(0.0, 1.0) as f64)
}

pub fn zoom_value(spp: f64, min_spp: f64) -> f32 {
    ((spp / min_spp.max(1e-9)).ln() / 200f64.ln()).clamp(0.0, 1.0) as f32
}

/// Imported audio files waiting for their analysis, to see whether each is a loop.
static LOOP_CHECK: std::sync::Mutex<Vec<std::path::PathBuf>> = std::sync::Mutex::new(Vec::new());

/// An imported file (stdefaults.rs): checked for being a loop once its analysis is in.
pub fn check_loop_after_analysis(file: &Path) {
    if let Ok(mut v) = LOOP_CHECK.lock() {
        v.push(file.to_path_buf());
    }
}

/// Loop detection on import, as Logic's: a short file whose analysed tempo makes it whole bars
/// (within 1.5 %) is a loop. Its beat map becomes that constant tempo with the downbeat at its
/// start, and its regions follow the project tempo. None when it isn't one.
pub fn detect_loop(map: &lg_audio::tempo::BeatMap, seconds: f64) -> Option<lg_audio::tempo::BeatMap> {
    if seconds > 60.0 {
        return None;
    }
    lg_audio::tempo::loop_fit(map, seconds, 0.015)
}

/// Each frame: imported files whose analysis is done get loop detection.
pub fn loop_frame(app: &mut App) {
    let waiting: Vec<std::path::PathBuf> = match LOOP_CHECK.lock() {
        Ok(v) if !v.is_empty() => v.clone(),
        _ => return,
    };
    let mut done = Vec::new();
    for f in waiting {
        if crate::smarttempo::analysing(app, &f) {
            continue;
        }
        done.push(f.clone());
        let Some(map) = app.audio_edit.st.maps.get(&f).map(|a| a.map.clone()) else { continue };
        let secs = app.project.as_ref().and_then(|p| p.tracks.iter().flat_map(|t| t.regions.iter()).find_map(|r| r.audio.as_ref().filter(|a| a.file == f).map(|a| a.seconds)));
        let Some(m) = secs.and_then(|s| detect_loop(&map, s)) else { continue };
        if let Some(a) = app.audio_edit.st.maps.get_mut(&f) {
            a.original = m.clone();
            a.map = m;
        }
        // the project tempo applied to its regions: they follow it
        let regions: Vec<(usize, usize)> = app.project.as_ref().map_or(Vec::new(), |p| {
            p.tracks.iter().enumerate().flat_map(|(t, tr)| tr.regions.iter().enumerate().filter(|(_, r)| r.audio.as_ref().is_some_and(|a| a.file == f)).map(move |(r, _)| (t, r))).collect()
        });
        for (t, r) in regions {
            let mut x = crate::audioedit::extras(app, t, r);
            x.follow = true;
            crate::audioedit::set_extras(app, t, r, x);
        }
        app.load_engine();
    }
    if let Ok(mut v) = LOOP_CHECK.lock() {
        v.retain(|p| !done.contains(p));
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn loops_detected_on_import() {
        use super::*;
        // 2 s at about 120 BPM in 4/4: one bar, a loop
        let map = lg_audio::tempo::BeatMap::constant(119.5, 0.0, 2.0, 4);
        let m = detect_loop(&map, 2.0).expect("a loop");
        assert!((m.tempo() - 120.0).abs() < 0.01 && !m.variable);
        // a long file isn't taken for a loop, nor one far from whole bars
        assert!(detect_loop(&map, 90.0).is_none());
        assert!(detect_loop(&lg_audio::tempo::BeatMap::constant(120.0, 0.0, 2.6, 4), 2.6).is_none());
    }

    #[test]
    fn selection_secs_zoom_slider() {
        use super::*;
        let beats = [0.0, 0.5, 1.0, 1.5];
        assert_eq!(sel_secs(&beats, Some((3, 1))), Some((0.5, 1.5)));
        assert_eq!(sel_secs(&beats, Some((2, 2))), None);
        assert_eq!(sel_secs(&beats, None), None);
        // a click right of the knob steps out a notch, left steps in, on the knob nothing
        assert_eq!(zoom_click(0.5, 0.9, 0.05, 0.1), 0.6);
        assert_eq!(zoom_click(0.5, 0.1, 0.05, 0.1), 0.4);
        assert_eq!(zoom_click(0.5, 0.52, 0.05, 0.1), 0.5);
        // left is zoomed in (fewer seconds per point)
        assert!(zoom_spp(0.0, 0.01) < zoom_spp(1.0, 0.01));
        assert!((zoom_value(zoom_spp(0.3, 0.01), 0.01) - 0.3).abs() < 1e-5);
    }

    use super::*;

    #[test]
    fn balance_right_lowers_the_click_left_the_audio() {
        assert_eq!(balance_gains(0.5), (1.0, 1.0));
        let (a, c) = balance_gains(1.0);
        assert_eq!((a, c), (1.0, 0.0));
        let (a, c) = balance_gains(0.0);
        assert_eq!((a, c), (0.0, 1.0));
    }

    #[test]
    fn option_zoom() {
        let (s, spp) = zoom_to(10.0, 0.1, 100.0, 200.0, 50.0, 400.0).unwrap();
        assert!((s - 15.0).abs() < 1e-9 && (spp - 0.025).abs() < 1e-9);
        assert!(zoom_to(0.0, 0.1, 10.0, 11.0, 0.0, 100.0).is_none());
        let (s, spp) = zoom_out(10.0, 0.1, 150.0, 50.0, 1.0);
        assert!((spp - 0.2).abs() < 1e-9 && (s - 0.0).abs() < 1e-9);
    }

    #[test]
    fn is_a_loop_makes_whole_bars() {
        let mut app = crate::tm::test_app();
        let f = std::path::PathBuf::from("/x/loop.wav");
        let m = lg_audio::tempo::BeatMap::constant(121.0, 0.1, 8.0, 4);
        app.audio_edit.st.maps.insert(f.clone(), crate::smarttempo::Analysis { original: m.clone(), map: m, undo: vec![], redo: vec![] });
        assert!(is_a_loop(&mut app, &f, 8.0));
        let a = &app.audio_edit.st.maps[&f];
        assert!((a.map.tempo() - 120.0).abs() < 0.01, "{}", a.map.tempo());
        assert_eq!(a.map.downbeat, 0);
        assert_eq!(a.undo.len(), 1);
    }
}
