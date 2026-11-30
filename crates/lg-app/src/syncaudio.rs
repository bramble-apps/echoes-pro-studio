//! Synchronization ▸ Audio: how the audio follows incoming MIDI Time Code, and the monitor that
//! shows how well it does. Core Audio's four modes:
//!
//! - MTC Continuous: regions start in sync and the project's speed (the engine's varispeed) is
//!   regulated continuously to the speed the timecode runs at; a lost lock relocates.
//! - MTC Trigger: regions start in sync, then play at the fixed nominal rate (no regulating,
//!   no relocating while playing). The nominal sample rates are 44.1, 48, 88.2, 96 and 192 kHz.
//! - MTC Trigger + Auto Speed Detection: as Trigger, but the speed of the source is monitored
//!   and the next start uses the adapted constant rate.
//! - External or Free: the audio hardware does all matching: Studio neither relocates nor
//!   changes the speed.
//!
//! The monitor's three sliders: MTC (the incoming timecode's speed against its nominal frame
//! rate), Sample Rate (the project's playing rate against the nominal one) and Deviation (the
//! distance between the audio position and the timecode: the phase between audio and MIDI).

use crate::app::App;
use egui::{pos2, vec2, Color32, Rect, Sense, Stroke};
use std::sync::Mutex;
use std::time::Instant;

pub const KEY_MODE: &str = "Synchronization / Audio / Core Audio:";
pub const KEY_NOMINAL: &str = "Synchronization / Audio / Nominal Sample Rate:";
/// The nominal sample rates MTC Trigger offers (kHz).
pub const NOMINAL: [&str; 5] = ["44.1 kHz", "48 kHz", "88.2 kHz", "96 kHz", "192 kHz"];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Continuous,
    Trigger,
    TriggerAuto,
    Free,
}

pub fn mode_of(name: &str) -> Mode {
    match name {
        "MTC Trigger" => Mode::Trigger,
        "MTC Trigger + Auto Speed Detection" => Mode::TriggerAuto,
        "External or Free" => Mode::Free,
        _ => Mode::Continuous,
    }
}

/// Validate MTC: how often incoming timecode is checked against the playhead.
pub const VALIDATE: [&str; 5] = ["Always", "Every 2nd Frame", "Every 4th Frame", "Every 8th Frame", "Every Second"];

/// The number of timecode messages between checks for a Validate MTC choice (25 = a second).
pub fn validate_every(choice: &str) -> u32 {
    match choice {
        "Every 2nd Frame" => 2,
        "Every 4th Frame" => 4,
        "Every 8th Frame" => 8,
        "Every Second" => 25,
        _ => 1,
    }
}

static VALIDATE_COUNT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

/// Whether this timecode message is checked against the playhead (always while stopped, so a
/// start is in sync; otherwise every N-th by Validate MTC).
pub fn validate_due(app: &App) -> bool {
    let n = validate_every(&app.proj.get("Synchronization / General / Validate MTC:"));
    let c = VALIDATE_COUNT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    n <= 1 || !app.playing() || c % n == 0
}

pub fn default_of(k: &str) -> Option<&'static str> {
    (k == KEY_NOMINAL).then_some("48 kHz")
}

/// A nominal rate's text → Hz.
pub fn nominal_hz(s: &str) -> f64 {
    s.trim_end_matches(" kHz").parse::<f64>().map_or(48_000.0, |k| k * 1000.0)
}

/// Deviation in percent of a measured speed ratio.
pub fn deviation_percent(ratio: f64) -> f64 {
    (ratio - 1.0) * 100.0
}

/// The speed the timecode ran at over the samples (timecode seconds per wall second), None
/// before half a second of running timecode has been seen.
pub fn speed_of(samples: &[(f64, f64)]) -> Option<f64> {
    let (first, last) = (samples.first()?, samples.last()?);
    let dt = last.0 - first.0;
    if dt < 0.5 || last.1 < first.1 {
        return None;
    }
    Some(((last.1 - first.1) / dt).clamp(0.5, 2.0))
}

#[derive(Default)]
struct Mon {
    /// (wall seconds since the first sample, timecode seconds)
    samples: Vec<(f64, f64)>,
    t0: Option<Instant>,
    speed: Option<f64>,
    /// The audio position's distance from the timecode (seconds), at the last message.
    phase: f64,
    /// Auto Speed Detection: the ratio the next start uses.
    adapted: f64,
    /// The varispeed this module set (so it is only undone when it set it).
    owned: bool,
    last_msg: Option<Instant>,
    was_locked: bool,
}

static MON: Mutex<Mon> = Mutex::new(Mon { samples: Vec::new(), t0: None, speed: None, phase: 0.0, adapted: 0.0, owned: false, last_msg: None, was_locked: false });

/// The speed ratio and the phase the monitor shows (None while no timecode runs).
pub fn readings() -> (Option<f64>, f64, f64) {
    let m = MON.lock().unwrap_or_else(|e| e.into_inner());
    let live = m.last_msg.is_some_and(|t| t.elapsed().as_millis() < 500);
    (m.speed.filter(|_| live), m.phase, m.adapted)
}

/// Whether following the timecode may jump the playhead to it (more than two frames apart):
/// Continuous always; the Trigger modes only to start in sync (while stopped); Free never.
pub fn may_locate(app: &App) -> bool {
    match mode_of(&app.proj.get(KEY_MODE)) {
        Mode::Continuous => true,
        Mode::Trigger | Mode::TriggerAuto => !app.playing(),
        Mode::Free => false,
    }
}

/// A full timecode time came in (`secs`) while following: the monitor's measurements and the
/// speed regulation of the mode. `tick_phase` is the audio position's distance from the
/// timecode in seconds.
pub fn on_mtc(app: &mut App, secs: f64, running: bool, phase: f64) {
    let mode = mode_of(&app.proj.get(KEY_MODE));
    let mut m = MON.lock().unwrap_or_else(|e| e.into_inner());
    let now = Instant::now();
    if m.last_msg.is_none_or(|t| t.elapsed().as_millis() > 800) {
        m.samples.clear();
        m.t0 = Some(now);
        m.speed = None;
    }
    m.last_msg = Some(now);
    m.phase = phase;
    let t0 = m.t0.unwrap_or(now);
    if running {
        m.samples.push((now.duration_since(t0).as_secs_f64(), secs));
        if m.samples.len() > 120 {
            m.samples.remove(0);
        }
        if let Some(s) = speed_of(&m.samples) {
            // (smoothed: the monitor and the regulation shouldn't jitter)
            m.speed = Some(m.speed.map_or(s, |o| o * 0.9 + s * 0.1));
        }
    }
    let locked = running && m.speed.is_some();
    let target = match mode {
        Mode::Continuous => m.speed.filter(|_| locked),
        Mode::TriggerAuto => {
            if let Some(s) = m.speed {
                m.adapted = s;
            }
            // (the adapted rate is used at the next launch: a start with a rate learned before)
            (!m.was_locked && m.adapted > 0.0).then_some(m.adapted)
        }
        _ => None,
    };
    m.was_locked = locked || m.was_locked && running;
    let owned = m.owned;
    let set = match target {
        Some(r) if (0.9..=1.1).contains(&r) => Some(r),
        _ if owned && mode != Mode::TriggerAuto => Some(1.0),
        _ => None,
    };
    if let Some(r) = set {
        m.owned = (r - 1.0).abs() > 1e-9;
        drop(m);
        if let Ok(mut e) = app.engine.lock() {
            e.varispeed = r;
        }
    }
}

/// Timecode stopped (the engine speed is the nominal one again unless Auto Speed Detection keeps
/// the adapted rate for the next start).
pub fn on_stop(app: &mut App) {
    let mode = mode_of(&app.proj.get(KEY_MODE));
    let mut m = MON.lock().unwrap_or_else(|e| e.into_inner());
    m.was_locked = false;
    m.samples.clear();
    if m.owned && mode != Mode::TriggerAuto {
        m.owned = false;
        drop(m);
        if let Ok(mut e) = app.engine.lock() {
            e.varispeed = 1.0;
        }
    }
}

/// A slider with its zero in the middle: `value` within ±`range`, `unit` after the number.
fn slider(ui: &mut egui::Ui, label: &str, value: Option<f64>, range: f64, unit: &str, decimals: usize) {
    ui.horizontal(|ui| {
        ui.add_sized([110.0, 18.0], egui::Label::new(label));
        let (r, _) = ui.allocate_exact_size(vec2(300.0, 18.0), Sense::hover());
        let p = ui.painter_at(r);
        let bar = Rect::from_center_size(r.center(), vec2(r.width(), 6.0));
        p.rect_filled(bar, 3.0, Color32::from_gray(0x42));
        p.vline(r.center().x, r.y_range(), Stroke::new(1.0, Color32::from_gray(0x90)));
        match value {
            Some(v) => {
                let x = r.center().x + (v / range).clamp(-1.0, 1.0) as f32 * r.width() / 2.0;
                let bad = v.abs() > range * 0.5;
                p.circle_filled(pos2(x, r.center().y), 6.0, if bad { Color32::from_rgb(0xe0, 0x9a, 0x30) } else { Color32::from_rgb(0x39, 0x7b, 0xf7) });
                ui.label(format!("{v:+.*} {unit}", decimals));
            }
            None => {
                ui.label(egui::RichText::new("—").color(crate::look::text_dim()));
            }
        }
    });
}

/// The Audio pane: the monitor and (MTC Trigger) the nominal sample rate.
pub fn pane(app: &mut App, ui: &mut egui::Ui) {
    let (speed, phase, adapted) = readings();
    let sr = app.engine.lock().map_or(1.0, |e| if e.varispeed > 0.0 { e.varispeed } else { 1.0 });
    let mode = mode_of(&app.proj.get(KEY_MODE));
    ui.label(egui::RichText::new("Monitor").strong());
    slider(ui, "MTC:", speed.map(deviation_percent), 0.5, "%", 3);
    slider(ui, "Sample Rate:", Some(deviation_percent(sr)), 0.5, "%", 3);
    slider(ui, "Deviation:", speed.map(|_| phase * 1000.0), 40.0, "ms", 1);
    if matches!(mode, Mode::Trigger | Mode::TriggerAuto) {
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            ui.label("Nominal Sample Rate:");
            let cur = app.proj.get(KEY_NOMINAL);
            egui::ComboBox::from_id_salt("sync-nominal").selected_text(&cur).show_ui(ui, |ui| {
                for n in NOMINAL {
                    if ui.selectable_label(cur == n, n).clicked() {
                        crate::projsettings::set(&mut app.proj, KEY_NOMINAL, n);
                    }
                }
            });
        });
        if mode == Mode::TriggerAuto && adapted > 0.0 {
            ui.label(egui::RichText::new(format!("Source speed detected: {:+.3} % (used at the next start)", deviation_percent(adapted))).small().color(crate::look::text_dim()));
        }
    }
    ui.add_space(4.0);
    ui.label(egui::RichText::new(match mode {
        Mode::Continuous => "MTC Continuous: starts in sync, then the project's speed follows the timecode's.",
        Mode::Trigger => "MTC Trigger: starts in sync, then plays at the fixed nominal rate.",
        Mode::TriggerAuto => "MTC Trigger + Auto Speed Detection: the source's speed is monitored; the next start uses it as a constant rate.",
        Mode::Free => "External or Free: the audio hardware matches rate and position; Studio leaves both alone.",
    }).small().color(crate::look::text_dim()));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn modes_speed_and_rates() {
        assert_eq!(mode_of("MTC Continuous"), Mode::Continuous);
        assert_eq!(mode_of("MTC Trigger"), Mode::Trigger);
        assert_eq!(mode_of("MTC Trigger + Auto Speed Detection"), Mode::TriggerAuto);
        assert_eq!(mode_of("External or Free"), Mode::Free);
        assert_eq!(NOMINAL.iter().map(|n| nominal_hz(n)).collect::<Vec<_>>(), vec![44_100.0, 48_000.0, 88_200.0, 96_000.0, 192_000.0]);
        // timecode running 0.1 % fast over a second
        let s: Vec<(f64, f64)> = (0..=10).map(|k| (k as f64 * 0.1, k as f64 * 0.1 * 1.001)).collect();
        let r = speed_of(&s).unwrap();
        assert!((deviation_percent(r) - 0.1).abs() < 1e-6);
        assert!(speed_of(&s[..3]).is_none());
        assert_eq!(default_of(KEY_NOMINAL), Some("48 kHz"));
        assert_eq!((validate_every("Always"), validate_every("Every 4th Frame"), validate_every("Every Second")), (1, 4, 25));
    }
}
