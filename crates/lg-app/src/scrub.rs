//! Scrubbing (Logic Pro 13, "Scrub a project"): with playback paused or stopped, dragging the
//! playhead in the ruler auditions the project, the drag's speed setting the playback speed.
//! MIDI regions are always scrubbed (their notes sound as the playhead passes them); audio
//! regions only with Settings ▸ Audio ▸ Editing ▸ Scrubbing with audio in Tracks area (with
//! audio regions selected: only those). Muted tracks and regions aren't scrubbed. Scrub Rewind
//! and Scrub Forward move the playhead a division back or on, scrubbing. Maximum Scrub Speed
//! (Normal, Double) caps how fast the audio may play; Scrub Response (Slow, Normal, Fast, Faster)
//! sets how quickly the scrub speed follows the drag.

use crate::app::App;

pub const COMMANDS: &[&str] = &["Scrub Rewind", "Scrub Forward"];

pub const SCRUB_AUDIO: &str = "Audio / Editing / Scrubbing with audio in Tracks area";
pub const MAX_SPEED: &str = "Audio / Editing / Maximum Scrub Speed:";
pub const RESPONSE: &str = "Audio / Editing / Scrub Response:";

thread_local! {
    /// The scrub's smoothed span per frame (seconds), for Scrub Response.
    static SPAN: std::cell::Cell<f64> = const { std::cell::Cell::new(0.0) };
    /// Scrubbed MIDI notes sounding: (when they stop, track, pitch).
    static OFFS: std::cell::RefCell<Vec<(f64, usize, u8)>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// The tracks that sound (not muted, not muted by another track's solo, not turned off).
fn audible(app: &App) -> Vec<bool> {
    let Some(p) = &app.project else { return Vec::new() };
    let solo = p.tracks.iter().any(|t| t.solo);
    p.tracks.iter().map(|t| !t.mute && !t.extra.set.off && (!solo || t.solo)).collect()
}

/// The MIDI notes a scrub from `a` to `b` (ticks, either way) passes: (track, pitch, velocity).
pub fn passed_notes(app: &App, a: f64, b: f64) -> Vec<(usize, u8, u8)> {
    let Some(p) = &app.project else { return Vec::new() };
    let (lo, hi) = (a.min(b), a.max(b));
    let ok = audible(app);
    let mut out = Vec::new();
    for (t, tr) in p.tracks.iter().enumerate() {
        if !ok.get(t).copied().unwrap_or(false) {
            continue;
        }
        for rg in tr.regions.iter().filter(|r| !r.muted && r.audio.is_none()) {
            for n in rg.notes.iter().filter(|n| !n.muted && (n.pos as f64) >= lo && (n.pos as f64) < hi && n.pos >= rg.start && n.pos < rg.start + rg.length) {
                out.push((t, n.pitch, n.velocity));
            }
        }
    }
    out
}

/// The audio regions a scrub plays: the selected audio regions, else every audible one.
pub fn audio_regions(app: &App) -> Vec<(usize, usize)> {
    let Some(p) = &app.project else { return Vec::new() };
    let sel: Vec<(usize, usize)> = app.region_selection().into_iter().filter(|&(t, r)| p.tracks.get(t).and_then(|x| x.regions.get(r)).is_some_and(|g| g.audio.is_some())).collect();
    if !sel.is_empty() {
        return sel;
    }
    let ok = audible(app);
    p.tracks.iter().enumerate().filter(|(t, _)| ok.get(*t).copied().unwrap_or(false)).flat_map(|(t, tr)| tr.regions.iter().enumerate().filter(|(_, g)| g.audio.is_some() && !g.muted).map(move |(r, _)| (t, r))).collect()
}

/// The playhead moved from `a` to `b` (ticks) by hand over `dt` seconds, not playing.
pub fn moved(app: &mut App, a: f64, b: f64, dt: f32) {
    if app.playing() || app.recording() || (a - b).abs() < 0.5 {
        return;
    }
    let now = app.ctx.input(|i| i.time);
    let notes = passed_notes(app, a, b);
    if !notes.is_empty() {
        if let Ok(mut e) = app.engine.lock() {
            for &(t, p, v) in &notes {
                e.live(t, p, v);
            }
        }
        OFFS.with(|o| o.borrow_mut().extend(notes.iter().map(|&(t, p, _)| (now + 0.12, t, p))));
        app.ctx.request_repaint();
    }
    if app.logic_settings.on(SCRUB_AUDIO) {
        let out = audio_mix(app, a, b, dt);
        if !out.is_empty() {
            crate::preview::play_samples(app, "scrub", out, 1.0);
        }
    }
}

/// The audio regions' sound from `a` to `b` (backwards when b < a), squeezed into `dt`
/// seconds (stereo, the output rate), at most the Maximum Scrub Speed.
fn audio_mix(app: &mut App, a: f64, b: f64, dt: f32) -> Vec<f32> {
    let (s0, s1) = (app.seconds_at(a.min(b)), app.seconds_at(a.max(b)));
    let max = if app.logic_settings.get(MAX_SPEED) == "Double" { 2.0 } else { 1.0 };
    let want = ((dt.clamp(0.008, 0.2) as f64) * crate::audio::rate() as f64) as usize;
    // Scrub Response: how quickly the scrub speed follows the drag (Slow lags most, Faster
    // follows at once)
    let k = match app.logic_settings.get(RESPONSE).as_str() {
        "Slow" => 0.25,
        "Fast" => 0.75,
        "Faster" => 1.0,
        _ => 0.5,
    };
    let span = SPAN.with(|c| {
        let v = c.get() + ((s1 - s0) - c.get()) * k;
        c.set(v);
        v
    });
    let span = span.min(max * dt as f64 * 4.0);
    let mut mix: Vec<f32> = Vec::new();
    for (t, r) in audio_regions(app) {
        if crate::regiontrim::ensure_loaded(app, t, r).is_none() {
            continue;
        }
        let Some(g) = app.project.as_ref().and_then(|p| p.tracks.get(t)?.regions.get(r)).cloned() else { continue };
        let Some(file) = g.audio.as_ref().map(|x| x.file.clone()) else { continue };
        let (gs, ge) = (app.seconds_at(g.start as f64), app.seconds_at((g.start + g.length) as f64));
        let (from, to) = (s0.max(gs), (s0 + span).min(ge));
        if to <= from {
            continue;
        }
        let x = crate::audioedit::extras(app, t, r);
        let Some(l) = crate::audioedit::loaded_ref(app, &file) else { continue };
        let rate = l.audio.rate as f64;
        let f0 = x.offset + ((from - gs) * rate) as usize;
        let f1 = x.offset + ((to - gs) * rate) as usize;
        let part = crate::aloops::to_engine(&l.audio.slice(f0..f1.max(f0)));
        // (placed where it falls in the scrubbed span)
        let at = (((from - s0) * crate::audio::rate() as f64) as usize) * 2;
        if mix.len() < at + part.len() {
            mix.resize(at + part.len(), 0.0);
        }
        for (k, v) in part.iter().enumerate() {
            mix[at + k] += v;
        }
    }
    if mix.is_empty() {
        return mix;
    }
    if b < a {
        let frames: Vec<[f32; 2]> = mix.chunks(2).rev().map(|f| [f[0], f.get(1).copied().unwrap_or(f[0])]).collect();
        mix = frames.into_iter().flatten().collect();
    }
    lg_audio::stretch::resample(&mix, 2, want.max(64))
}

/// Each frame: scrubbed notes stop after a moment.
pub fn frame(app: &mut App) {
    let now = app.ctx.input(|i| i.time);
    let due: Vec<(usize, u8)> = OFFS.with(|o| {
        let mut o = o.borrow_mut();
        let due = o.iter().filter(|x| x.0 <= now).map(|x| (x.1, x.2)).collect();
        o.retain(|x| x.0 > now);
        due
    });
    if !due.is_empty() {
        if let Ok(mut e) = app.engine.lock() {
            for (t, p) in due {
                e.live(t, p, 0);
            }
        }
    }
    if OFFS.with(|o| !o.borrow().is_empty()) {
        app.ctx.request_repaint();
    }
}

pub fn command(app: &mut App, name: &str) -> bool {
    let step = (app.bar_ticks() / 16).max(1) as f64;
    let d = match name {
        "Scrub Rewind" => -step,
        "Scrub Forward" => step,
        _ => return false,
    };
    let a = app.position();
    let b = (a + d).max(0.0);
    app.locate(b);
    moved(app, a, b, 0.1);
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scrubbing_passes_notes_but_not_muted_ones() {
        let mut app = crate::tm::test_app();
        let (t, _) = app.project.as_ref().unwrap().tracks.iter().enumerate().find(|(_, tr)| tr.regions.iter().any(|r| r.audio.is_none() && !r.notes.is_empty())).unwrap();
        let rg = app.project.as_ref().unwrap().tracks[t].regions.iter().find(|r| r.audio.is_none() && !r.notes.is_empty()).unwrap().clone();
        let n = rg.notes.iter().find(|n| n.pos >= rg.start && n.pos < rg.start + rg.length).unwrap();
        let (a, b) = (n.pos as f64 - 1.0, n.pos as f64 + 1.0);
        assert!(passed_notes(&app, a, b).iter().any(|x| x.0 == t && x.1 == n.pitch));
        // backwards too
        assert!(passed_notes(&app, b, a).iter().any(|x| x.0 == t));
        app.project.as_mut().unwrap().tracks[t].mute = true;
        assert!(!passed_notes(&app, a, b).iter().any(|x| x.0 == t), "a muted track isn't scrubbed");
        // Scrub Forward moves the playhead a division on
        app.locate(0.0);
        assert!(command(&mut app, "Scrub Forward"));
        assert_eq!(app.position(), (app.bar_ticks() / 16) as f64);
        assert!(command(&mut app, "Scrub Rewind"));
        assert_eq!(app.position(), 0.0);
    }
}
