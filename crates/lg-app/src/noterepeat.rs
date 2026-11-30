//! Note Repeat (Logic's toolbar button and the Note Repeat key command): while its window is
//! open, a held note — from a MIDI keyboard or Musical Typing — plays again and again at the
//! chosen Rate, with the Velocity it was played with ("As played") or a fixed one, each repeat
//! lasting the Gate's share of the rate. Played while recording, the repeats are what gets
//! recorded.

use egui::vec2;

use crate::app::App;

/// The commands this file runs (build.rs and tool/checklist.py read the list).
pub const COMMANDS: &[&str] = &["Note Repeat"];

/// The Rate pop-up: name and ticks (a quarter note is 960).
pub const RATES: [(&str, u32); 10] = [
    ("1/4", 960), ("1/4T", 640), ("1/8", 480), ("1/8T", 320), ("1/16", 240), ("1/16T", 160), ("1/32", 120), ("1/32T", 80), ("1/64", 60), ("1/64T", 40),
];

/// The window's settings (Velocity None: As played; Gate in percent) and the extended
/// settings' limits.
#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    pub rate: u32,
    pub velocity: Option<u8>,
    pub gate: u8,
    pub extended: bool,
    pub rate_min: u32,
    pub rate_max: u32,
    pub gate_min: u8,
    pub gate_max: u8,
    pub vel_min: i8,
    pub vel_max: i8,
    /// The remote key (a pitch) and its On/Off button: off (the default), Note Repeat works
    /// while the window is open; on, only while the remote key is held.
    pub remote_key: u8,
    pub remote_on: bool,
    /// The extended settings' checkboxes: Rate, Velocity and Gate follow the MIDI controller
    /// (the keyboard's pressure, or the modulation wheel) between their Min and Max.
    pub ctl_rate: bool,
    pub ctl_vel: bool,
    pub ctl_gate: bool,
    /// The velocity offset the controller sets (added to each hit's velocity).
    pub vel_offset: i8,
}

impl Default for Settings {
    fn default() -> Self {
        Settings { rate: 240, velocity: None, gate: 50, extended: false, rate_min: 60, rate_max: 960, gate_min: 1, gate_max: 100, vel_min: -64, vel_max: 63, remote_key: 24, remote_on: false, ctl_rate: false, ctl_vel: false, ctl_gate: false, vel_offset: 0 }
    }
}

/// A held note being repeated: when it was struck, its velocity, the next hit and when the
/// sounding one ends (seconds), whether it sounds, and where recording put the first hit.
#[derive(Clone, Debug, PartialEq)]
struct Voice {
    pitch: u8,
    velocity: u8,
    next: f64,
    off_at: f64,
    sounding: bool,
    first_pos: u32,
}

#[derive(Clone, Debug, Default)]
struct State {
    open: bool,
    settings: Settings,
    /// The controller's last value (pressure or the modulation wheel), None before any.
    ctrl: Option<u8>,
    voices: Vec<Voice>,
    track: usize,
}

fn id() -> egui::Id {
    egui::Id::new("lg-note-repeat")
}

fn with<R>(ctx: &egui::Context, f: impl FnOnce(&mut State) -> R) -> R {
    ctx.data_mut(|d| f(d.get_temp_mut_or_default::<State>(id())))
}

pub fn active(ctx: &egui::Context) -> bool {
    with(ctx, |s| s.open)
}

pub fn command(app: &mut App, ctx: &egui::Context, name: &str) -> bool {
    if name != "Note Repeat" {
        return false;
    }
    let stop = with(ctx, |s| {
        s.open = !s.open;
        if s.open { Vec::new() } else { std::mem::take(&mut s.voices) }
    });
    silence(app, &stop);
    true
}

fn silence(app: &mut App, voices: &[Voice]) {
    let t = app.armed.iter().min().copied().or(app.selected_track).unwrap_or(0);
    if let Ok(mut e) = app.engine.lock() {
        for v in voices.iter().filter(|v| v.sounding) {
            e.live(t, v.pitch, 0);
        }
    }
}

/// One repeat's velocity: as played or the window's (plus the controller's offset).
pub fn hit_velocity(s: &Settings, played: u8) -> u8 {
    (s.velocity.unwrap_or(played) as i16 + s.vel_offset as i16).clamp(1, 127) as u8
}

/// The settings as the controller (0-127) moves the checked ones between their Min and Max:
/// more pressure, a faster rate, a longer gate, a higher velocity offset.
pub fn controlled(s: &Settings, ctrl: Option<u8>) -> Settings {
    let mut o = s.clone();
    let Some(c) = ctrl else { return o };
    let f = c as f32 / 127.0;
    if s.ctl_rate {
        // (the rates from Min to Max, slowest first; the controller picks one)
        let (slow, fast) = (s.rate_min.max(s.rate_max), s.rate_min.min(s.rate_max));
        let mut span: Vec<u32> = RATES.iter().map(|r| r.1).filter(|r| (fast..=slow).contains(r)).collect();
        span.sort_unstable_by(|a, b| b.cmp(a));
        if !span.is_empty() {
            o.rate = span[((f * (span.len() - 1) as f32).round() as usize).min(span.len() - 1)];
        }
    }
    if s.ctl_gate {
        let (lo, hi) = (s.gate_min.min(s.gate_max) as f32, s.gate_max.max(s.gate_min) as f32);
        o.gate = (lo + (hi - lo) * f).round().clamp(1.0, 100.0) as u8;
    }
    if s.ctl_vel {
        let (lo, hi) = (s.vel_min.min(s.vel_max) as f32, s.vel_max.max(s.vel_min) as f32);
        o.vel_offset = (lo + (hi - lo) * f).round() as i8;
    }
    o
}

/// A MIDI message from the keyboard: channel or key pressure and the modulation wheel are the
/// controller the checked settings follow.
pub fn controller_in(ctx: &egui::Context, status: u8, a: u8, b: u8) {
    let v = match status & 0xF0 {
        0xD0 => a,
        0xA0 => b,
        0xB0 if a == 1 => b,
        _ => return,
    };
    with(ctx, |s| {
        if s.open {
            s.ctrl = Some(v);
        }
    });
}

/// Seconds between repeats at `bpm`.
pub fn interval(s: &Settings, bpm: f64) -> f64 {
    s.rate as f64 / 960.0 * 60.0 / bpm.max(1.0)
}

/// What happens between `from` and `to` (seconds) to a voice: the note-offs and new hits, in
/// order — (time, true = hit / false = off).
fn advance(v: &mut Voice, s: &Settings, every: f64, to: f64) -> Vec<(f64, bool)> {
    let mut out = Vec::new();
    loop {
        let off_first = v.sounding && v.off_at <= v.next;
        if off_first && v.off_at <= to {
            out.push((v.off_at, false));
            v.sounding = false;
        } else if v.next <= to {
            if v.sounding {
                out.push((v.next, false));
            }
            out.push((v.next, true));
            v.sounding = true;
            v.off_at = v.next + every * s.gate.clamp(1, 100) as f64 / 100.0;
            v.next += every;
        } else {
            break;
        }
    }
    out
}

/// Each frame: repeats the held notes while the window is open.
pub fn frame(app: &mut App, ctx: &egui::Context) {
    if !active(ctx) {
        return;
    }
    let now = ctx.input(|i| i.time);
    let bpm = app.tempo();
    let held: Vec<(u8, u8, f64)> = app.live.held.iter().map(|(&p, &(pos, v))| (p, v, pos)).collect();
    let t = app.armed.iter().min().copied().or(app.selected_track).unwrap_or(0);
    let (settings, mut voices) = with(ctx, |s| (controlled(&s.settings, s.ctrl), std::mem::take(&mut s.voices)));
    // the remote key: with its On/Off button on, the repeats only while it is held (it never
    // repeats itself)
    let pitches: Vec<u8> = held.iter().map(|h| h.0).collect();
    let held: Vec<(u8, u8, f64)> = if settings.remote_on {
        if crate::spoterase::remote_allows(true, settings.remote_key, &pitches) { held.into_iter().filter(|h| h.0 != settings.remote_key).collect() } else { Vec::new() }
    } else {
        held
    };
    let every = interval(&settings, bpm);
    let tick_len = (settings.rate as f64 * settings.gate.clamp(1, 100) as f64 / 100.0).max(1.0) as u32;
    // notes released: their voices end (and a recorded note keeps only its first hit's length)
    let (gone, mut keep): (Vec<Voice>, Vec<Voice>) = voices.drain(..).partition(|v| !held.iter().any(|h| h.0 == v.pitch));
    silence(app, &gone);
    if app.recording() {
        for v in &gone {
            if let Some(n) = app.recorded.iter_mut().rev().find(|n| n.pitch == v.pitch && n.pos == v.first_pos) {
                n.len = n.len.min(tick_len);
            }
        }
    }
    // new notes: the press is the first hit
    for (pitch, vel, pos) in held {
        if !keep.iter().any(|v| v.pitch == pitch) {
            keep.push(Voice { pitch, velocity: vel, next: now + every, off_at: now + every * settings.gate.clamp(1, 100) as f64 / 100.0, sounding: true, first_pos: pos.max(0.0) as u32 });
        }
    }
    let pos = app.position().max(0.0) as u32;
    let recording = app.recording();
    for v in keep.iter_mut() {
        for (_, hit) in advance(v, &settings, every, now) {
            if let Ok(mut e) = app.engine.lock() {
                e.live(t, v.pitch, if hit { hit_velocity(&settings, v.velocity) } else { 0 });
            }
            if hit && recording {
                app.recorded.push(lg_core::events::Note { channel: 0, pitch: v.pitch, velocity: hit_velocity(&settings, v.velocity), pos, len: tick_len, muted: false });
            }
        }
    }
    let busy = !keep.is_empty();
    with(ctx, |s| {
        s.voices = keep;
        s.track = t;
    });
    if busy {
        ctx.request_repaint();
    }
}

/// The Note Repeat window.
pub fn window(app: &mut App, ctx: &egui::Context) {
    let (mut open, mut s) = with(ctx, |st| (st.open, st.settings.clone()));
    if !open {
        return;
    }
    egui::Window::new("Note Repeat").open(&mut open).collapsible(false).resizable(false).default_size(vec2(260.0, 0.0)).show(ctx, |ui| {
        ui.horizontal(|ui| {
            let arrow = if s.extended { "▾" } else { "▸" };
            if ui.add(egui::Button::new(arrow).frame(false)).on_hover_text("Extended settings").clicked() {
                s.extended = !s.extended;
            }
            ui.add_space(4.0);
            egui::Grid::new("nr-grid").num_columns(2).spacing(vec2(10.0, 6.0)).show(ui, |ui| {
                ui.label("Rate");
                let name = RATES.iter().find(|r| r.1 == s.rate).map_or("1/16", |r| r.0);
                egui::ComboBox::from_id_salt("nr-rate").selected_text(name).show_ui(ui, |ui| {
                    for (n, v) in RATES {
                        ui.selectable_value(&mut s.rate, v, n);
                    }
                });
                ui.end_row();
                ui.label("Velocity");
                let mut as_played = s.velocity.is_none();
                ui.horizontal(|ui| {
                    if ui.checkbox(&mut as_played, "As played").changed() {
                        s.velocity = if as_played { None } else { Some(100) };
                    }
                    if let Some(v) = s.velocity.as_mut() {
                        ui.add(egui::DragValue::new(v).range(1..=127));
                    }
                });
                ui.end_row();
                ui.label("Gate");
                ui.add(egui::DragValue::new(&mut s.gate).range(1..=100).suffix(" %"));
                ui.end_row();
            });
        });
        ui.horizontal(|ui| {
            ui.label("Remote key:");
            ui.add(egui::DragValue::new(&mut s.remote_key).range(0..=127).custom_formatter(|v, _| crate::app::note_name(v as u8)));
            let on = s.remote_on;
            if ui.add(egui::Button::selectable(on, if on { "On" } else { "Off" })).on_hover_text("On: Note Repeat works only while the remote key is held").clicked() {
                s.remote_on = !on;
            }
        });
        if s.extended {
            ui.separator();
            egui::Grid::new("nr-ext").num_columns(3).spacing(vec2(10.0, 6.0)).show(ui, |ui| {
                ui.label("");
                ui.label("Min");
                ui.label("Max");
                ui.end_row();
                // (checked: the keyboard's pressure or the modulation wheel moves it between Min and Max)
                ui.checkbox(&mut s.ctl_rate, "Rate").on_hover_text("Controlled by MIDI (pressure or modulation wheel)");
                for v in [&mut s.rate_min, &mut s.rate_max] {
                    let name = RATES.iter().find(|r| r.1 == *v).map_or("1/16", |r| r.0);
                    egui::ComboBox::from_id_salt(("nr-rr", v as *const u32 as usize)).selected_text(name).width(70.0).show_ui(ui, |ui| {
                        for (n, x) in RATES {
                            ui.selectable_value(v, x, n);
                        }
                    });
                }
                ui.end_row();
                ui.checkbox(&mut s.ctl_gate, "Gate").on_hover_text("Controlled by MIDI (pressure or modulation wheel)");
                ui.add(egui::DragValue::new(&mut s.gate_min).range(1..=100).suffix(" %"));
                ui.add(egui::DragValue::new(&mut s.gate_max).range(1..=100).suffix(" %"));
                ui.end_row();
                ui.checkbox(&mut s.ctl_vel, "Velocity offset").on_hover_text("Controlled by MIDI (pressure or modulation wheel)");
                ui.add(egui::DragValue::new(&mut s.vel_min).range(-127..=0));
                ui.add(egui::DragValue::new(&mut s.vel_max).range(0..=127));
                ui.end_row();
            });
            // the limits keep the main values inside them
            s.gate = s.gate.clamp(s.gate_min.min(s.gate_max), s.gate_max.max(s.gate_min));
        }
        // lower left: Key Remote shows a keyboard whose keys set the Rate and the Gate
        ui.separator();
        let kr_id = egui::Id::new("nr-key-remote");
        let mut kr = ui.data(|d| d.get_temp::<bool>(kr_id)).unwrap_or(false);
        if ui.checkbox(&mut kr, "Key Remote").changed() {
            ui.data_mut(|d| d.insert_temp(kr_id, kr));
        }
        if kr {
            if let Some(k) = remote_keyboard(ui, &s) {
                apply_remote_key(&mut s, k);
            }
        }
    });
    let stop = with(ctx, |st| {
        st.settings = s;
        st.open = open;
        if open { Vec::new() } else { std::mem::take(&mut st.voices) }
    });
    silence(app, &stop);
}

/// The Key Remote keyboard's gate keys (after the ten rate keys).
pub const REMOTE_GATES: [u8; 4] = [25, 50, 75, 100];

/// Key `k` of the Key Remote keyboard: the first ten set the Rate (RATES order), the next four
/// the Gate.
pub fn apply_remote_key(s: &mut Settings, k: usize) {
    if let Some(r) = RATES.get(k) {
        s.rate = r.1;
    } else if let Some(&g) = REMOTE_GATES.get(k - RATES.len()) {
        s.gate = g;
    }
}

/// The Key Remote keyboard (14 keys, each labelled with what it sets; the current Rate and
/// Gate keys lit): the key clicked.
fn remote_keyboard(ui: &mut egui::Ui, s: &Settings) -> Option<usize> {
    let n = RATES.len() + REMOTE_GATES.len();
    let (rect, _) = ui.allocate_exact_size(vec2(n as f32 * 22.0, 56.0), egui::Sense::hover());
    let p = ui.painter_at(rect);
    let mut hit = None;
    for k in 0..n {
        let r = egui::Rect::from_min_size(egui::pos2(rect.min.x + k as f32 * 22.0, rect.min.y), vec2(21.0, 56.0));
        let on = RATES.get(k).map_or_else(|| REMOTE_GATES.get(k - RATES.len()) == Some(&s.gate), |x| x.1 == s.rate);
        let resp = ui.interact(r, ui.id().with(("nr-kr", k)), egui::Sense::click());
        p.rect_filled(r, 2.0, if on { crate::look::accent() } else if resp.hovered() { egui::Color32::from_gray(0xdd) } else { egui::Color32::from_gray(0xf2) });
        let label = RATES.get(k).map_or_else(|| format!("{}%", REMOTE_GATES[k - RATES.len()]), |x| x.0.to_string());
        p.text(egui::pos2(r.center().x, r.max.y - 8.0), egui::Align2::CENTER_CENTER, label, crate::look::regular(8.0), egui::Color32::from_gray(0x30));
        if resp.clicked() {
            hit = Some(k);
        }
    }
    hit
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn key_remote_keys() {
        let mut s = Settings::default();
        apply_remote_key(&mut s, 2);
        assert_eq!(s.rate, 480);
        apply_remote_key(&mut s, RATES.len() + 3);
        assert_eq!(s.gate, 100);
    }

    #[test]
    fn repeats_at_the_rate_with_the_gate() {
        let s = Settings::default();
        // 1/16 at 120 bpm: every 0.125 s; the gate is half of it
        let every = interval(&s, 120.0);
        assert!((every - 0.125).abs() < 1e-9);
        let mut v = Voice { pitch: 60, velocity: 90, next: every, off_at: every / 2.0, sounding: true, first_pos: 0 };
        let ev = advance(&mut v, &s, every, 0.5);
        let hits: Vec<f64> = ev.iter().filter(|e| e.1).map(|e| e.0).collect();
        assert_eq!(hits.len(), 4);
        assert!((hits[1] - 0.25).abs() < 1e-9);
        // each hit is followed by its off half a step later
        let offs: Vec<f64> = ev.iter().filter(|e| !e.1).map(|e| e.0).collect();
        assert!((offs[0] - 0.0625).abs() < 1e-9 && (offs[1] - 0.1875).abs() < 1e-9);
        // velocity: as played by default, else the fixed one
        assert_eq!(hit_velocity(&s, 77), 77);
        assert_eq!(hit_velocity(&Settings { velocity: Some(110), ..s.clone() }, 77), 110);
        // a 100% gate: the off comes with the next hit
        let full = Settings { gate: 100, ..s };
        let mut v = Voice { pitch: 60, velocity: 90, next: every, off_at: every, sounding: true, first_pos: 0 };
        let ev = advance(&mut v, &full, every, every * 2.0 + 0.01);
        assert_eq!(ev.iter().filter(|e| e.1).count(), 2);
        assert_eq!(ev.iter().filter(|e| !e.1).count(), 2);
    }

    #[test]
    fn the_controller_moves_checked_settings_between_min_and_max() {
        let s = Settings { ctl_rate: true, ctl_gate: true, ctl_vel: true, rate_min: 480, rate_max: 120, gate_min: 20, gate_max: 80, vel_min: -20, vel_max: 30, ..Settings::default() };
        let lo = controlled(&s, Some(0));
        let hi = controlled(&s, Some(127));
        // (no pressure: the slowest rate, the shortest gate, the lowest offset)
        assert_eq!((lo.rate, lo.gate, lo.vel_offset), (480, 20, -20));
        assert_eq!((hi.rate, hi.gate, hi.vel_offset), (120, 80, 30));
        assert_eq!(hit_velocity(&hi, 100), 127);
        assert_eq!(hit_velocity(&lo, 100), 80);
        // unchecked, or no controller yet: the window's values
        let off = Settings { ctl_rate: false, ..s.clone() };
        assert_eq!(controlled(&off, Some(127)).rate, off.rate);
        assert_eq!(controlled(&s, None), s);
    }
}
