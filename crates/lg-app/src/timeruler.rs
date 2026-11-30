//! Project Settings ▸ General ▸ Use musical grid off: the Tracks area's ruler reads in time
//! (minutes:seconds at round steps) instead of bar numbers.

use crate::app::App;

/// The step between labels (seconds) for at least `min_px` between them.
pub fn step_secs(px_per_sec: f64, min_px: f64) -> f64 {
    const STEPS: [f64; 14] = [0.1, 0.25, 0.5, 1.0, 2.0, 5.0, 10.0, 15.0, 30.0, 60.0, 120.0, 300.0, 600.0, 1800.0];
    STEPS.iter().copied().find(|s| s * px_per_sec >= min_px).unwrap_or(3600.0)
}

/// "0:05", "1:30", "1:00:00", or with tenths when the step is under a second ("0:02.5").
pub fn label(secs: f64, step: f64) -> String {
    let s = secs.max(0.0);
    let whole = s.floor() as u64;
    let (h, m, sec) = (whole / 3600, whole / 60 % 60, whole % 60);
    let base = if h > 0 { format!("{h}:{m:02}:{sec:02}") } else { format!("{m}:{sec:02}") };
    if step < 1.0 {
        let tenths = ((s - s.floor()) * 10.0).round() as u64 % 10;
        format!("{base}.{tenths}")
    } else {
        base
    }
}

/// The tick at `secs` from bar 1 (through the tempo changes).
pub fn tick_at(app: &App, secs: f64) -> f64 {
    let (mut lo, mut hi) = (0.0f64, 1.0f64);
    while app.seconds_at(hi) < secs && hi < 1e12 {
        hi *= 2.0;
    }
    for _ in 0..50 {
        let mid = (lo + hi) / 2.0;
        if app.seconds_at(mid) < secs { lo = mid } else { hi = mid }
    }
    (lo + hi) / 2.0
}

/// The labels between two ticks: (tick, text).
pub fn labels(app: &App, from_tick: f64, to_tick: f64, px_per_tick: f64) -> Vec<(f64, String)> {
    let (s0, s1) = (app.seconds_at(from_tick.max(0.0)), app.seconds_at(to_tick.max(0.0)));
    if s1 <= s0 {
        return Vec::new();
    }
    let px_per_sec = (to_tick - from_tick) * px_per_tick / (s1 - s0);
    let step = step_secs(px_per_sec, 56.0);
    let mut out = Vec::new();
    let mut s = (s0 / step).floor() * step;
    while s <= s1 && out.len() < 400 {
        if s >= 0.0 {
            out.push((tick_at(app, s), label(s, step)));
        }
        s += step;
    }
    out
}

/// Settings ▸ View ▸ Display Time As is one of the SMPTE formats: the time ruler reads in SMPTE
/// time code.
pub fn smpte_shown(app: &App) -> bool {
    app.logic_settings.get(crate::prefs::DISPLAY_TIME).starts_with("SMPTE")
}

/// A SMPTE ruler label: the time code at `secs` from bar 1, offset by the project's bar 1 SMPTE
/// time (so an added movie's time code reads on the ruler), frames dropped from whole seconds.
pub fn smpte_label(secs: f64, offset: f64, fps: f64, drop: bool, step: f64) -> String {
    let t = crate::projsettings::smpte_text(secs + offset, fps, drop);
    if step >= 1.0 { t[..t.len() - 3].to_string() } else { t }
}

/// The SMPTE labels between two ticks: (tick, text).
pub fn smpte_labels(app: &App, from_tick: f64, to_tick: f64, px_per_tick: f64) -> Vec<(f64, String)> {
    let (s0, s1) = (app.seconds_at(from_tick.max(0.0)), app.seconds_at(to_tick.max(0.0)));
    if s1 <= s0 {
        return Vec::new();
    }
    let (off, fps, drop) = crate::projsettings::smpte(&app.proj);
    let px_per_sec = (to_tick - from_tick) * px_per_tick / (s1 - s0);
    // (time code is wider than m:ss)
    let step = step_secs(px_per_sec, 80.0);
    let mut out = Vec::new();
    let mut s = (s0 / step).floor() * step;
    while s <= s1 && out.len() < 400 {
        if s >= 0.0 {
            out.push((tick_at(app, s), smpte_label(s, off, fps, drop, step)));
        }
        s += step;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn smpte_labels_add_the_projects_start_time() {
        // (bar 1 at 01:00:00:00, 25 fps)
        assert_eq!(smpte_label(5.0, 3600.0, 25.0, false, 1.0), "01:00:05");
        assert_eq!(smpte_label(0.5, 3600.0, 25.0, false, 0.5), "01:00:00:12");
        assert_eq!(smpte_label(61.0, 0.0, 29.97, true, 0.25), "00:01:01;00");
    }

    #[test]
    fn steps_and_labels() {
        assert_eq!(step_secs(100.0, 56.0), 1.0);
        assert_eq!(step_secs(10.0, 56.0), 10.0);
        assert_eq!(label(65.0, 1.0), "1:05");
        assert_eq!(label(3725.0, 5.0), "1:02:05");
        assert_eq!(label(2.5, 0.5), "0:02.5");
    }
}
