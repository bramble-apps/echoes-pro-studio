//! Logic's custom plug-in editors for the effects whose guide pages describe one (the
//! Controls view stays one click away): Remix FX (XY pads, Gater, Downsampler, Reverse /
//! Scratch / Tape Stop), Beat Breaker (edit modes, slices, patterns, Randomize), Step FX (three
//! step modulators, XY pad, effects order), Delay Designer (tap display, Tap pads, tap parameter
//! bar), Pedalboard (Pedal Browser, Pedal area with buses, Macro controls), Mastering Assistant
//! (analysis, meters, spectrum and EQ curves), Space Designer (IR modes, Load IR, the response),
//! Match EQ (learn, curves), Pitch Correction (the keyboard), and the meters (Level, Loudness,
//! Correlation, MultiMeter, BPM Counter, Tuner).
//!
//! Every view edits the plug-in through its parameters (the custom views' stored state is in
//! hidden parameters), so Compare, Copy / Paste, settings and undo work the same as in Controls.

#[allow(unused_imports)]
use crate::menuscroll::{PopupFit as _, ResponseFit as _, UiFit as _};
use std::collections::HashMap;

use egui::{Align2, Color32, Pos2, Rect, Sense, Stroke, pos2, vec2};

use crate::app::App;
use crate::look;
use lg_dsp::Param;

/// The effect names Studio now has beyond the first set (the Audio FX menu's entries).
#[allow(dead_code)]
pub const COMMANDS: &[&str] = &[
    "Remix FX", "Beat Breaker", "Step FX", "Spring Box", "Tie Dye Delay", "Candy Fuzz", "Double Dragon", "Fuzz Machine", "Grinder", "Grit", "Happy Face Fuzz", "Hi-Drive", "Monster Fuzz", "OctaFuzz", "Rawk! Distortion", "Tube Burner", "Squash Compressor", "Auto-Funk", "Classic Wah", "Modern Wah", "Graphic EQ", "Flange Factory", "Heavenly Chorus", "Phase Tripper", "Phaze 2", "Retro Chorus", "Roswell Ringer", "Roto Phase", "Spin Box", "The Vibe", "Trem-O-Tone", "Dr. Octave", "Wham",
    "Sample Delay", "Distortion II", "Phase Distortion", "Expander", "Single Band EQ", "Linear Phase EQ", "Match EQ", "Fuzz-Wah", "Spectral Gate", "Direction Mixer", "EVOC 20 Filterbank", "EVOC 20 TrackOscillator", "Modulation Delay", "Ringshifter", "Rotor Cabinet", "Scanner Vibrato", "Spreader", "Pitch Correction", "Pitch Shifter", "Vocal Transformer", "EnVerb", "Quantec Room Simulator", "SilverVerb", "SubBass", "Test Oscillator",
    "BPM Counter", "Correlation Meter", "Level Meter", "Loudness Meter", "MultiMeter", "Tuner",
];

/// What the running effect shows: its readouts and the curves the view asked for.
#[derive(Default)]
pub struct Live {
    pub readouts: Vec<(&'static str, f32)>,
    pub curves: HashMap<String, Vec<f32>>,
}

impl Live {
    pub(crate) fn get(&self, name: &str) -> Option<f32> {
        self.readouts.iter().find(|r| r.0 == name).map(|r| r.1)
    }
    pub(crate) fn curve(&self, name: &str) -> &[f32] {
        self.curves.get(name).map(|v| v.as_slice()).unwrap_or(&[])
    }
}

/// Something a view asks the app to do (it needs more than parameters).
pub enum Action {
    /// Mastering Assistant: render the mix (the cycle, if set) and analyze it.
    Reanalyze,
    /// Space Designer: pick a WAV, copy it into the IR folder, select it (true: Load IR &
    /// Init, also resetting every envelope).
    LoadIr(bool),
    /// Match EQ: learn the current (false) or reference (true) spectrum from an audio file.
    LearnFromFile(bool),
    /// Beat Breaker: save the edited pattern under a name / load a saved one.
    SavePattern(String),
    LoadPattern(std::path::PathBuf),
    /// Auto Sampler: Sample (name it, then sample), Cancel, a key of its keyboard (velocity 0:
    /// released).
    AutoSample,
    AutoSampleCancel,
    PlayKey(u8, u8),
    /// I/O utility: Latency Detection (Ping) on the running insert.
    Ping,
}

const EDITORS: &[&str] = &["Amp Designer", "Bass Amp Designer", "Guitar Amp Pro", "Fuzz-Wah", "Compressor", "Noise Gate", "Limiter", "Quantec Room Simulator", "Auto Sampler", "Phat FX", "ChromaVerb", "Channel EQ", "Linear Phase EQ", "Remix FX", "Beat Breaker", "Step FX", "Delay Designer", "Ringshifter", "EVOC 20 Filterbank", "EVOC 20 TrackOscillator", "Stereo Delay", "Tape Delay", "Echo", "Pedalboard", "Mastering Assistant", "Space Designer", "Match EQ", "Pitch Correction", "DeEsser 2", "Level Meter", "Loudness Meter", "Correlation Meter", "MultiMeter", "BPM Counter", "Tuner", "Vintage Tube EQ", lg_fx::io_util::NAME];

pub fn has_editor(name: &str) -> bool {
    EDITORS.contains(&name) || crate::fxdisp::has(name) || crate::pedalface::has(name)
}

pub fn default_size(name: &str) -> egui::Vec2 {
    if let Some(s) = crate::fxdisp::default_size(name).or_else(|| crate::ampview::default_size(name)).or_else(|| crate::pedalface::default_size(name)) {
        return s;
    }
    if name == "Fuzz-Wah" {
        return vec2(560.0, 560.0);
    }
    match name {
        "Compressor" => crate::compview::SIZE,
        "Noise Gate" => crate::ngview::SIZE,
        "Limiter" => crate::limview::SIZE,
        "Quantec Room Simulator" => vec2(780.0, 720.0),
        "Auto Sampler" => vec2(740.0, 800.0),
        "Phat FX" => vec2(780.0, 760.0),
        "ChromaVerb" => crate::cvview::SIZE,
        "MultiMeter" => vec2(800.0, 680.0),
        "Level Meter" => vec2(320.0, 480.0),
        "Loudness Meter" => vec2(380.0, 480.0),
        "Correlation Meter" => vec2(440.0, 260.0),
        "BPM Counter" => vec2(380.0, 300.0),
        "Tuner" => vec2(440.0, 440.0),
        "Delay Designer" => vec2(780.0, 760.0),
        "Stereo Delay" => vec2(620.0, 620.0),
        "EVOC 20 Filterbank" => vec2(780.0, 640.0),
        "Ringshifter" => vec2(560.0, 760.0),
        "EVOC 20 TrackOscillator" => vec2(640.0, 820.0),
        "Tape Delay" | "Echo" => vec2(520.0, 560.0),
        "Pedalboard" => vec2(1040.0, 680.0),
        "Remix FX" | "Beat Breaker" | "Step FX" | "Mastering Assistant" => vec2(760.0, 560.0),
        "Space Designer" => vec2(680.0, 520.0),
        "DeEsser 2" => vec2(520.0, 520.0),
        "Match EQ" => vec2(720.0, 620.0),
        // (Logic's Channel EQ window at 100 %: 1028 × 552 points with its header and footer)
        "Channel EQ" | "Linear Phase EQ" => vec2(1014.0, 540.0),
        _ => vec2(520.0, 460.0),
    }
}

pub fn curves_for(name: &str) -> &'static [&'static str] {
    match name {
        "Beat Breaker" => &["input", "output"],
        "Mastering Assistant" => &["spectrum", "eq"],
        "Space Designer" => &["ir"],
        "Match EQ" => &["current", "reference", "eq", "eq_r", "analyzer"],
        "Channel EQ" | "Linear Phase EQ" => &["analyzer"],
        "MultiMeter" => &["spectrum", "spectrum_hold", "goniometer"],
        _ => &[],
    }
}

pub(crate) fn v(params: &[Param], values: &[f32], id: u32) -> f32 {
    params.iter().position(|p| p.id == id).map_or(0.0, |i| values[i])
}

fn pick<'a>(params: &'a [Param], values: &[f32], ids: &[u32]) -> (Vec<Param>, Vec<f32>) {
    let mut p = Vec::new();
    let mut vv = Vec::new();
    for id in ids {
        if let Some(i) = params.iter().position(|x| x.id == *id) {
            let mut q = params[i].clone();
            q.hidden = false;
            p.push(q);
            vv.push(values[i]);
        }
    }
    let _: &'a [Param] = params;
    (p, vv)
}

/// Rows (Controls style) for the given parameter ids.
pub(crate) fn rows(ui: &mut egui::Ui, params: &[Param], values: &[f32], ids: &[u32], salt: &str) -> Vec<(u32, f32)> {
    let (p, vv) = pick(params, values, ids);
    crate::pluginwin::control_rows(ui, &p, &vv, &[], salt)
}

pub(crate) fn button_at(ui: &mut egui::Ui, r: Rect, id: egui::Id, label: &str, on: bool) -> egui::Response {
    button(ui, r, id, label, on)
}

fn button(ui: &mut egui::Ui, r: Rect, id: egui::Id, label: &str, on: bool) -> egui::Response {
    let resp = ui.interact(r, id, Sense::click_and_drag());
    let p = ui.painter();
    let fill = if on { look::accent() } else if resp.hovered() { look::button_on() } else { look::group_bg() };
    p.rect_filled(r, 5.0, fill);
    p.text(r.center(), Align2::CENTER_CENTER, label, look::regular(12.0), if on { Color32::WHITE } else { look::text() });
    resp
}

fn panel(ui: &mut egui::Ui, h: f32) -> (Rect, egui::Painter) {
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), h), Sense::hover());
    let p = ui.painter().clone();
    p.rect_filled(r, 6.0, look::lcd_bg());
    (r, p)
}

/// A horizontal meter bar: value in dB from lo to hi.
fn meter(p: &egui::Painter, r: Rect, db: f32, lo: f32, hi: f32, label: &str) {
    p.rect_filled(r, 2.0, look::group_bg());
    let f = ((db - lo) / (hi - lo)).clamp(0.0, 1.0);
    let col = if db > -0.1 { look::record_red() } else if db > -3.0 { Color32::from_rgb(0xe8, 0xc0, 0x30) } else { Color32::from_rgb(0x40, 0xc0, 0x60) };
    p.rect_filled(Rect::from_min_size(r.min, vec2(r.width() * f, r.height())), 2.0, col);
    p.text(r.right_center() + vec2(6.0, 0.0), Align2::LEFT_CENTER, format!("{label} {}", if db <= -119.0 { "−∞".to_string() } else { format!("{db:.1}") }), look::regular(11.0), look::text());
}

fn curve_line(p: &egui::Painter, r: Rect, ys: &[f32], lo: f32, hi: f32, col: Color32, w: f32) {
    if ys.len() < 2 {
        return;
    }
    let pts: Vec<Pos2> = ys.iter().enumerate().map(|(i, y)| pos2(r.min.x + r.width() * i as f32 / (ys.len() - 1) as f32, r.max.y - r.height() * ((y - lo) / (hi - lo)).clamp(0.0, 1.0))).collect();
    p.add(egui::Shape::line(pts, Stroke::new(w, col)));
}

/// The editor for a plug-in; the parameters it changed and an action for the app.
pub fn editor(ui: &mut egui::Ui, name: &str, params: &[Param], values: &[f32], live: &Live, slot: (usize, usize)) -> (Vec<(u32, f32)>, Option<Action>) {
    let mut set = Vec::new();
    let mut act = None;
    egui::ScrollArea::vertical().id_salt(("fx-editor", slot)).auto_shrink([false, false]).show(ui, |ui| match name {
        "Compressor" => crate::compview::view(ui, params, values, live, slot, &mut set),
        "Noise Gate" => crate::ngview::view(ui, params, values, live, slot, &mut set),
        "Limiter" => crate::limview::view(ui, params, values, live, slot, &mut set),
        "Quantec Room Simulator" => crate::qrsview::view(ui, params, values, live, &mut set),
        "Phat FX" => crate::phatview::view(ui, params, values, &mut set),
        "ChromaVerb" => crate::cvview::view(ui, params, values, live, &mut set),
        "Auto Sampler" => crate::autosampler::view(ui, params, values, live, &mut set, &mut act),
        "Channel EQ" | "Linear Phase EQ" => crate::eqview::view(ui, params, values, live.curve("analyzer"), slot, &mut set),
        "Remix FX" => remix(ui, params, values, &mut set),
        "Beat Breaker" => beat_breaker(ui, params, values, live, slot, &mut set, &mut act),
        "Step FX" => step_fx(ui, params, values, live, slot, &mut set),
        "Delay Designer" => delay_designer(ui, params, values, &mut set),
        "Ringshifter" => crate::ringview::view(ui, params, values, &mut set),
        "EVOC 20 Filterbank" | "EVOC 20 TrackOscillator" => crate::evocview::view(ui, name, params, values, &mut set),
        "Stereo Delay" | "Tape Delay" | "Echo" => crate::delayview::view(ui, name, params, values, &mut set),
        "Pedalboard" => pedalboard(ui, params, values, &mut set),
        "Amp Designer" | "Bass Amp Designer" | "Guitar Amp Pro" => crate::ampview::view(ui, name, params, values, &mut set),
        "Fuzz-Wah" => crate::fwview::view(ui, params, values, &mut set),
        "Mastering Assistant" => mastering(ui, params, values, live, &mut set, &mut act),
        "Space Designer" => space(ui, params, values, live, &mut set, &mut act),
        "Match EQ" => crate::meqview::view(ui, params, values, live, slot, &mut set, &mut act),
        "Direction Mixer" => set.extend(crate::spacebar::direction_mixer(ui, params, values)),
        "Pitch Correction" => pitch_correction(ui, params, values, live, &mut set),
        "DeEsser 2" => deesser(ui, params, values, live, &mut set),
        "Vintage Tube EQ" => tube_eq(ui, params, values, &mut set),
        lg_fx::io_util::NAME => crate::ioview::view(ui, params, values, live, slot, &mut set, &mut act),
        n if crate::fxdisp::has(n) => crate::fxdisp::view(ui, name, params, values, live, slot, &mut set),
        n if crate::pedalface::has(n) => crate::pedalface::window_view(ui, name, params, values, &mut set),
        _ => crate::meterview::view(ui, name, params, values, live, slot, &mut set),
    });
    (set, act)
}

// ---------------------------------------------------------------------------------------------
// Remix FX

fn remix(ui: &mut egui::Ui, params: &[Param], values: &[f32], set: &mut Vec<(u32, f32)>) {
    use lg_fx::remix_fx::*;
    let g = |id| v(params, values, id);
    let w = ui.available_width();
    let (area, _) = ui.allocate_exact_size(vec2(w, 300.0), Sense::hover());
    let pad = 260.0f32.min((w - 140.0) / 2.0);
    for side in 0..2 {
        let right = side == 1;
        let x0 = if right { area.max.x - pad } else { area.min.x };
        let r = Rect::from_min_size(pos2(x0, area.min.y + 30.0), vec2(pad, pad));
        let fx_id = if right { RIGHT_FX } else { LEFT_FX };
        let lock_id = if right { RIGHT_LOCK } else { LEFT_LOCK };
        let e = g(fx_id).round() as usize;
        // the pad's pop-up and FX Lock
        let menu_r = Rect::from_min_size(pos2(x0, area.min.y), vec2(pad - 60.0, 24.0));
        if let Some(k) = crate::widgets::choice_slot(ui, menu_r, ui.scope_id().with(("rfx-menu", side)), e, XY_EFFECTS) {
            set.push((fx_id, k as f32));
        }
        let lock = g(lock_id) >= 0.5;
        let lr = Rect::from_min_size(pos2(x0 + pad - 54.0, area.min.y), vec2(54.0, 24.0));
        if button(ui, lr, ui.scope_id().with(("rfx-lock", side)), "FX Lock", lock).clicked() {
            set.push((lock_id, if lock { 0.0 } else { 1.0 }));
        }
        let p = ui.painter().clone();
        let on = g(fx_on(e)) >= 0.5;
        p.rect_filled(r, 8.0, if on { look::mix(look::lcd_bg(), look::accent(), 0.25) } else { look::lcd_bg() });
        p.rect_stroke(r, 8.0, Stroke::new(1.0, look::line()), egui::StrokeKind::Inside);
        let axes = [("Cutoff", "Resonance"), ("Rate", "Depth"), ("Rate", "Depth"), ("Rate", "Mix"), ("Time", "Mix"), ("Time", "Feedback")][e.min(5)];
        p.text(r.center_bottom() + vec2(0.0, -6.0), Align2::CENTER_BOTTOM, axes.0, look::regular(11.0), look::text_dim());
        p.text(r.left_center() + vec2(6.0, 0.0), Align2::LEFT_CENTER, axes.1, look::regular(11.0), look::text_dim());
        // every effect this pad has running (a locked one keeps its dot)
        for k in 0..XY_EFFECTS.len() {
            if g(fx_on(k)) >= 0.5 {
                let c = pos2(r.min.x + r.width() * g(fx_x(k)), r.max.y - r.height() * g(fx_y(k)));
                p.circle_filled(c, if k == e { 9.0 } else { 6.0 }, if k == e { look::accent() } else { look::text_dim() });
            }
        }
        let resp = ui.interact(r, ui.scope_id().with(("rfx-pad", side)), Sense::click_and_drag());
        if let Some(pp) = resp.interact_pointer_pos().filter(|_| resp.is_pointer_button_down_on()) {
            let x = ((pp.x - r.min.x) / r.width()).clamp(0.0, 1.0);
            let y = ((r.max.y - pp.y) / r.height()).clamp(0.0, 1.0);
            set.push((fx_x(e), x));
            set.push((fx_y(e), y));
            if !on {
                set.push((fx_on(e), 1.0));
            }
        } else if (resp.drag_stopped() || resp.clicked()) && !lock {
            set.push((fx_on(e), 0.0));
        }
    }
    // Gater and Downsampler sliders, Reset, between the pads
    let mid = Rect::from_min_max(pos2(area.min.x + pad + 10.0, area.min.y + 30.0), pos2(area.max.x - pad - 10.0, area.min.y + 30.0 + pad));
    let p = ui.painter().clone();
    for (k, (id, label)) in [(GATER, "Gater"), (DOWNSAMPLER, "Downsampler")].iter().enumerate() {
        let col = Rect::from_min_size(pos2(mid.min.x + k as f32 * mid.width() / 2.0 + 8.0, mid.min.y + 20.0), vec2(mid.width() / 2.0 - 16.0, mid.height() - 60.0));
        p.rect_filled(col, 4.0, look::group_bg());
        let val = g(*id);
        p.rect_filled(Rect::from_min_max(pos2(col.min.x, col.max.y - col.height() * val), col.max), 4.0, look::accent());
        p.text(col.center_top() - vec2(0.0, 4.0), Align2::CENTER_BOTTOM, *label, look::regular(11.0), look::text());
        let resp = ui.interact(col, ui.scope_id().with(("rfx-sl", k)), Sense::click_and_drag());
        if let Some(pp) = resp.interact_pointer_pos().filter(|_| resp.is_pointer_button_down_on()) {
            set.push((*id, ((col.max.y - pp.y) / col.height()).clamp(0.0, 1.0)));
        }
        if resp.double_clicked() {
            set.push((*id, 0.0));
        }
        let mut sv = val;
        if crate::finescroll::apply(ui, &resp, &mut sv, 0.0, 1.0) {
            set.push((*id, sv));
        }
    }
    let rr = Rect::from_center_size(pos2(mid.center().x, mid.max.y - 14.0), vec2(70.0, 24.0));
    if button(ui, rr, ui.scope_id().with("rfx-reset"), "Reset", false).clicked() {
        set.push((RESET, 1.0));
    }
    // Reverse, Scratch, Tape Stop: held buttons; where pressed sets the variation
    ui.add_space(8.0);
    let (br, _) = ui.allocate_exact_size(vec2(ui.available_width(), 44.0), Sense::hover());
    for (k, (id, var, label)) in [(REVERSE, REVERSE_VAR, "Reverse"), (SCRATCH, SCRATCH_VAR, "Scratch"), (TAPE_STOP, TAPE_STOP_VAR, "Tape Stop")].iter().enumerate() {
        let r = Rect::from_min_size(pos2(br.min.x + k as f32 * br.width() / 3.0 + 6.0, br.min.y), vec2(br.width() / 3.0 - 12.0, 40.0));
        let held = g(*id) >= 0.5;
        let resp = button(ui, r, ui.scope_id().with(("rfx-btn", k)), label, held);
        if resp.is_pointer_button_down_on() {
            if !held {
                if let Some(pp) = resp.interact_pointer_pos() {
                    let side = ((pp.x - r.center().x) / (r.width() / 2.0)).clamp(-1.0, 1.0);
                    // the outer thirds pick the variation, the middle the plain effect
                    set.push((*var, if side.abs() < 0.33 { 0.0 } else { side.signum() }));
                }
                set.push((*id, 1.0));
            }
        } else if held {
            set.push((*id, 0.0));
        }
    }
    ui.add_space(6.0);
    let le = g(LEFT_FX).round() as u32;
    let re = g(RIGHT_FX).round() as u32;
    let setting = |e: u32| [FILTER_MODE, WOBBLE_TIME, ORBIT_MODE, REPEATER_TIME, REVERB_COLOR, DELAY_TIME][e.min(5) as usize];
    // the Settings button shows the extra parameters of the selected effects
    let sid = ui.id().with("rfx-settings-open");
    let open = ui.data(|d| d.get_temp::<bool>(sid)).unwrap_or(true);
    let (sr, _) = ui.allocate_exact_size(vec2(80.0, 24.0), Sense::hover());
    if button(ui, sr, ui.scope_id().with("rfx-settings"), "Settings", open).clicked() {
        ui.data_mut(|d| d.insert_temp(sid, !open));
    }
    if open {
        set.extend(rows(ui, params, values, &[setting(le), setting(re), GATER_TIME, NOISE, DS_MODE, REVERSE_TIME, SCRATCH_TIME, TAPE_STOP_TIME], "rfx-set"));
    }
}

// ---------------------------------------------------------------------------------------------
// Beat Breaker

pub(crate) const MODE_COLORS: [Color32; 6] = [Color32::from_rgb(0xf0, 0x90, 0x30), Color32::from_rgb(0xe0, 0x40, 0xc0), Color32::from_rgb(0x30, 0xd0, 0xe0), Color32::from_rgb(0x90, 0x60, 0xf0), Color32::from_rgb(0xf0, 0xd0, 0x40), Color32::from_rgb(0x50, 0xd0, 0x70)];

pub fn patterns_dir() -> Option<std::path::PathBuf> {
    crate::pluginwin::settings_dir("Beat Breaker").map(|d| d.join("patterns"))
}

fn beat_breaker(ui: &mut egui::Ui, params: &[Param], values: &[f32], live: &Live, slot: (usize, usize), set: &mut Vec<(u32, f32)>, act: &mut Option<Action>) {
    use lg_fx::beat_breaker::*;
    let g = |id| v(params, values, id);
    let mode = g(EDIT_MODE).round() as usize;
    let pat = (g(EDITING).round() as usize).clamp(1, 10) - 1;
    let len = LENGTH_BEATS[(g(pat_len(pat)).round() as usize).min(LENGTH_BEATS.len() - 1)];
    let count = (g(pat_count(pat)).round() as usize).clamp(1, MAX_SLICES);
    let sel = (g(SELECTED).round() as usize).min(count - 1);
    // the edit mode buttons, Randomize, the global controls
    ui.horizontal(|ui| {
        for (k, m) in MODES.iter().enumerate() {
            let b = egui::Button::new(egui::RichText::new(*m).color(if k == mode { Color32::BLACK } else { MODE_COLORS[k] })).fill(if k == mode { MODE_COLORS[k] } else { look::group_bg() });
            if ui.add(b).clicked() {
                set.push((EDIT_MODE, k as f32));
            }
        }
        ui.separator();
        crate::bbpat::randomize_button(ui, params, values, slot, mode, set);
    });
    // the selected slice's parameters, at the top of the Main Editor
    let sel_ids: Vec<u32> = match mode {
        0 => vec![SEL + F_OUT as u32, SEL + F_IN as u32, SEL + F_SPEED as u32, SEL + F_TCURVE as u32],
        1 => vec![SEL + F_OUT as u32, SEL + F_REP as u32],
        2 => vec![SEL + F_OUT as u32, SEL + F_FTYPE as u32, SEL + F_CUT as u32, SEL + F_CSLOPE as u32, SEL + F_CCURVE as u32],
        3 => vec![SEL + F_OUT as u32, SEL + F_RES as u32],
        4 => vec![SEL + F_OUT as u32, SEL + F_VOL as u32, SEL + F_VSLOPE as u32, SEL + F_VCURVE as u32],
        _ => vec![SEL + F_OUT as u32, SEL + F_PAN as u32, SEL + F_PSLOPE as u32, SEL + F_PCURVE as u32],
    };
    ui.label(egui::RichText::new(format!("Slice {}", sel + 1)).color(MODE_COLORS[mode]));
    set.extend(rows(ui, params, values, &sel_ids, "bb-sel"));
    // the Slice Editor strip and the slices
    let (strip, _) = ui.allocate_exact_size(vec2(ui.available_width(), 22.0), Sense::hover());
    let (full, _) = ui.allocate_exact_size(vec2(ui.available_width(), 180.0), Sense::hover());
    // the input buffer at the far left (the pattern's length top to bottom, the playhead at the
    // part being played), the output slices beside it
    let buf = Rect::from_min_max(full.min, pos2(full.min.x + 34.0, full.max.y));
    let area = Rect::from_min_max(pos2(full.min.x + 40.0, full.min.y), full.max);
    let p = ui.painter().clone();
    p.rect_filled(strip, 3.0, look::group_bg());
    p.rect_filled(buf, 6.0, look::lcd_bg());
    for b in 0..=(len as usize) {
        let y = buf.max.y - buf.height() * (b as f32 / len).clamp(0.0, 1.0);
        p.hline(buf.x_range(), y, Stroke::new(0.5, look::grid_line()));
    }
    if let Some(ib) = live.get("Input Beat") {
        let y = buf.max.y - buf.height() * (ib / len).clamp(0.0, 1.0);
        p.hline(buf.x_range(), y, Stroke::new(2.0, look::accent()));
    }
    // the incoming audio (the pattern's length bottom to top)
    let inp = live.curve("input");
    if !inp.is_empty() {
        let n = inp.len() as f32;
        for (b, a) in inp.iter().enumerate() {
            let y = buf.max.y - buf.height() * (b as f32 + 0.5) / n;
            let hw = a.sqrt().min(1.0) * (buf.width() * 0.5 - 2.0);
            p.hline(buf.center().x - hw..=buf.center().x + hw, y, Stroke::new(1.0, look::mix(look::lcd_bg(), Color32::WHITE, 0.55)));
        }
    }
    p.text(buf.center_top() + vec2(0.0, 2.0), Align2::CENTER_TOP, "In", look::regular(9.0), look::text_dim());
    p.rect_filled(area, 6.0, look::lcd_bg());
    let bx = |b: f32| area.min.x + area.width() * (b / len).clamp(0.0, 1.0);
    let fields: Vec<[f32; NF]> = (0..count).map(|s| std::array::from_fn(|f| g(slice_id(pat, s, f)))).collect();
    let main_field = [F_IN, F_REP, F_CUT, F_RES, F_VOL, F_PAN][mode];
    let (lo, hi) = (FIELDS[main_field].1, if main_field == F_IN { len } else { FIELDS[main_field].2 });
    // beat grid
    for b in 0..=(len as usize * 4) {
        let x = bx(b as f32 / 4.0);
        p.vline(x, area.y_range(), Stroke::new(if b % 4 == 0 { 1.0 } else { 0.5 }, look::grid_line()));
    }
    let playing = live.get("Playing Slice").map(|v| v as usize);
    for (s, f) in fields.iter().enumerate() {
        let x0 = bx(f[F_OUT]);
        let x1 = fields.get(s + 1).map_or(area.max.x, |n| bx(n[F_OUT]));
        let col = MODE_COLORS[mode];
        let r = Rect::from_min_max(pos2(x0 + 1.0, area.min.y + 2.0), pos2(x1 - 1.0, area.max.y - 2.0));
        if s == sel {
            p.rect_filled(r, 3.0, look::mix(look::lcd_bg(), col, 0.18));
        }
        if playing == Some(s) {
            p.rect_stroke(r, 3.0, Stroke::new(1.5, look::text()), egui::StrokeKind::Inside);
        }
        let t = ((f[main_field] - lo) / (hi - lo).max(1e-6)).clamp(0.0, 1.0);
        let y = r.max.y - r.height() * t;
        if mode == 0 {
            // Time: the mapping line from the input beat, slope = speed
            let speed = f[F_SPEED] / 100.0;
            let seg = (x1 - x0) / f[F_REP].max(1.0);
            let yy = |b: f32| r.max.y - r.height() * (b / len).clamp(0.0, 1.0);
            let dur = (x1 - x0) / area.width() * len;
            let b0 = if speed < 0.0 { f[F_IN] + dur } else { f[F_IN] };
            p.line_segment([pos2(x0, yy(b0)), pos2(x0 + seg, yy(b0 + speed * dur / f[F_REP].max(1.0)))], Stroke::new(2.0, col));
        } else if mode == 1 {
            let reps = f[F_REP].round().max(1.0) as usize;
            for k in 0..reps {
                let w = (x1 - x0) / reps as f32;
                p.rect_filled(Rect::from_min_max(pos2(x0 + k as f32 * w + 2.0, r.max.y - 30.0), pos2(x0 + (k + 1) as f32 * w - 2.0, r.max.y - 4.0)), 2.0, col);
            }
        } else {
            // the value with its slope through the slice
            let slope = match mode {
                2 => f[F_CSLOPE],
                4 => f[F_VSLOPE],
                5 => f[F_PSLOPE] / 2.0,
                _ => 0.0,
            };
            let y1 = r.max.y - r.height() * (t + slope).clamp(0.0, 1.0);
            p.line_segment([pos2(x0, y), pos2(x1, y1)], Stroke::new(3.0, col));
        }
        // the slice marker
        let mr = Rect::from_center_size(pos2(x0, strip.center().y), vec2(10.0, strip.height()));
        p.rect_filled(mr, 2.0, if s == sel { col } else { look::text_dim() });
        if s > 0 {
            let resp = ui.interact(mr, ui.scope_id().with(("bb-mark", s)), Sense::click_and_drag());
            if resp.double_clicked() {
                // delete the marker: the slices after it move down
                let mut rest: Vec<[f32; NF]> = fields.clone();
                rest.remove(s);
                set.push((pat_count(pat), rest.len() as f32));
                for (k, ff) in rest.iter().enumerate() {
                    for (fi, val) in ff.iter().enumerate() {
                        set.push((slice_id(pat, k, fi), *val));
                    }
                }
                return;
            }
            if let Some(pp) = resp.interact_pointer_pos().filter(|_| resp.dragged()) {
                set.push((SELECTED, s as f32));
                let b = ((pp.x - area.min.x) / area.width() * len).clamp(fields[s - 1][F_OUT] + 0.0625, fields.get(s + 1).map_or(len, |n| n[F_OUT]) - 0.0625);
                set.push((SEL + F_OUT as u32, b));
            }
        }
        // click selects, vertical drag sets the main value, horizontal the second, ⌘-drag Curve
        let resp = ui.interact(r, ui.scope_id().with(("bb-slice", s)), Sense::click_and_drag());
        if resp.clicked() {
            set.push((SELECTED, s as f32));
        }
        if resp.dragged() {
            set.push((SELECTED, s as f32));
            let d = resp.drag_delta();
            let cmd = ui.input(|i| i.modifiers.command);
            let (vf, hf, cf) = match mode {
                0 => (F_IN, Some(F_SPEED), Some(F_TCURVE)),
                1 => (F_REP, None, None),
                2 => (F_CUT, Some(F_CSLOPE), Some(F_CCURVE)),
                3 => (F_RES, None, None),
                4 => (F_VOL, Some(F_VSLOPE), Some(F_VCURVE)),
                _ => (F_PAN, Some(F_PSLOPE), Some(F_PCURVE)),
            };
            if cmd {
                if let Some(cf) = cf {
                    set.push((SEL + cf as u32, (f[cf] - d.y / 100.0).clamp(-1.0, 1.0)));
                }
            } else if d.x.abs() > d.y.abs() {
                if let Some(hf) = hf {
                    let (a, b) = (FIELDS[hf].1, FIELDS[hf].2);
                    set.push((SEL + hf as u32, (f[hf] + d.x / 200.0 * (b - a)).clamp(a, b)));
                }
            } else {
                let (a, b) = (lo, hi);
                set.push((SEL + vf as u32, (f[vf] - d.y / r.height() * (b - a)).clamp(a, b)));
            }
        }
    }
    // the sliced output waveform, in the centre of the section under the Slice Editor strip
    let outw = live.curve("output");
    if !outw.is_empty() {
        let n = outw.len() as f32;
        let wp = p.with_clip_rect(area);
        for (b, a) in outw.iter().enumerate() {
            let x = area.min.x + area.width() * (b as f32 + 0.5) / n;
            let hh = a.sqrt().min(1.0) * (area.height() * 0.5 - 4.0);
            wp.vline(x, area.center().y - hh..=area.center().y + hh, Stroke::new((area.width() / n).max(1.0), MODE_COLORS[mode].gamma_multiply(0.45)));
        }
    }
    // a click on an empty part of the strip adds a slice marker
    let sresp = ui.interact(strip, ui.scope_id().with("bb-strip"), Sense::click());
    if sresp.clicked() && count < MAX_SLICES {
        if let Some(pp) = sresp.interact_pointer_pos() {
            let b = (pp.x - area.min.x) / area.width() * len;
            let snap = [0.0, 1.0, 0.5, 0.25, 0.125][(g(SNAP_OUT).round() as usize).min(4)];
            let b = if snap > 0.0 { (b / snap).round() * snap } else { b }.clamp(0.0, len - 0.0625);
            if !fields.iter().any(|f| (f[F_OUT] - b).abs() < 1e-3) {
                let mut all = fields.clone();
                let mut nf: [f32; NF] = std::array::from_fn(|k| FIELDS[k].3);
                nf[F_OUT] = b;
                nf[F_IN] = b;
                all.push(nf);
                all.sort_by(|a, c| a[F_OUT].partial_cmp(&c[F_OUT]).unwrap());
                set.push((pat_count(pat), all.len() as f32));
                for (k, ff) in all.iter().enumerate() {
                    for (fi, val) in ff.iter().enumerate() {
                        set.push((slice_id(pat, k, fi), *val));
                    }
                }
            }
        }
    }
    set.extend(rows(ui, params, values, &[LENGTH, DECLICK, BYPASS_BELOW, MIX], "bb-glob"));
    // the pattern buttons, Pattern Slot Edit and its Pattern menu
    crate::bbpat::pattern_row(ui, params, values, slot, set, act);
    // randomization settings of the current mode
    egui::CollapsingHeader::new("Randomization").id_salt("bb-rand").show(ui, |ui| {
        let ids: Vec<u32> = RAND_NAMES.iter().enumerate().filter(|(_, r)| r.1 == mode || (mode == 0 && r.1 == 6)).map(|(k, _)| RAND + k as u32).collect();
        set.extend(rows(ui, params, values, &ids, "bb-rnd"));
        if mode == 1 {
            crate::bbpat::repeat_buttons(ui, params, values, set);
        }
    });
    egui::CollapsingHeader::new("More").id_salt("bb-more").show(ui, |ui| {
        set.extend(rows(ui, params, values, &[SNAP_OUT, SNAP_IN, SNAP_SPD, SNAP_CUT, SNAP_RES, SNAP_VOL, SNAP_PAN], "bb-snap"));
    });
}

// ---------------------------------------------------------------------------------------------
// Step FX

fn step_fx(ui: &mut egui::Ui, params: &[Param], values: &[f32], live: &Live, slot: (usize, usize), set: &mut Vec<(u32, f32)>) {
    crate::stepfxview::view(ui, params, values, live, slot, set);
}

// ---------------------------------------------------------------------------------------------
// Delay Designer

/// Where Delay Designer's tap recording progress (0..1) is handed to the Tap display.
pub(crate) fn ui_dd_rec_id() -> egui::Id {
    egui::Id::new("dd-rec-progress")
}

fn delay_designer(ui: &mut egui::Ui, params: &[Param], values: &[f32], set: &mut Vec<(u32, f32)>) {
    use lg_fx::delay_designer::*;
    let _ = (params, values);
    let tp_id = ui.scope_id().with("dd-tappads");
    let mut rec: Option<(f64, Vec<f32>)> = ui.data(|d| d.get_temp(tp_id));
    let now = ui.input(|i| i.time);
    // (tap recording: the red bar below the view buttons runs for the ten seconds it can last)
    let progress = rec.as_ref().map(|r| (((now - r.0) / 10.0) as f32).clamp(0.0, 1.0));
    ui.data_mut(|d| d.insert_temp(ui_dd_rec_id(), progress));
    crate::ddview::display(ui, params, values, set);
    // the Tap pads
    ui.horizontal(|ui| {
        match &mut rec {
            None => {
                if ui.button("Start").on_hover_text("Erases the taps and starts tap recording").clicked() {
                    rec = Some((now, Vec::new()));
                    set.push((FEEDBACK, 0.0));
                    // (Start erases every tap)
                    for k in 0..TAPS {
                        set.push((tap_id(k, T_ON), 0.0));
                    }
                }
            }
            Some((t0, times)) => {
                if ui.button("Tap").clicked() && times.len() < TAPS {
                    times.push(((now - *t0) * 1000.0) as f32);
                }
                let last = ui.button("Last Tap").clicked();
                if last || now - *t0 > 10.0 || times.len() >= TAPS {
                    let mut ts = times.clone();
                    if last {
                        ts.push(((now - *t0) * 1000.0) as f32);
                    }
                    for k in 0..TAPS {
                        set.push((tap_id(k, T_ON), 0.0));
                    }
                    for (k, t) in ts.iter().enumerate().take(TAPS) {
                        for (f, (_, _, _, d, _)) in FIELDS.iter().enumerate() {
                            set.push((tap_id(k, f), *d));
                        }
                        set.push((tap_id(k, T_ON), 1.0));
                        set.push((tap_id(k, T_DELAY), t.max(1.0)));
                    }
                    if !ts.is_empty() {
                        set.push((FEEDBACK_TAP, (ts.len().min(TAPS) - 1) as f32));
                        set.push((FEEDBACK, 1.0));
                    }
                    rec = None;
                } else {
                    ui.label(egui::RichText::new(format!("recording taps… {}", times.len())).color(look::record_red()));
                    ui.ctx().request_repaint();
                }
            }
        }
    });
    ui.data_mut(|d| match rec {
        Some(r) => {
            d.insert_temp(tp_id, r);
        }
        None => {
            d.remove::<(f64, Vec<f32>)>(tp_id);
        }
    });
    crate::ddview::bar_head(ui, params, values, set);
    // (a surround instance: the angle / diversity go in a surround panner in place of Pan)
    let surround = params.iter().any(|p| p.id == SEL + T_ANGLE as u32);
    let tap_ids: Vec<u32> = (1..FIELDS.len() as u32).filter(|f| !(surround && matches!(*f as usize, T_ANGLE | T_DIV))).map(|f| SEL + f).collect();
    let before = set.len();
    set.extend(rows(ui, params, values, &tap_ids, "dd-bar"));
    if surround {
        let (ang, div) = (v(params, values, SEL + T_ANGLE as u32), v(params, values, SEL + T_DIV as u32) / 100.0);
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new("Surround").color(look::text_dim()));
            let (r, _) = ui.allocate_exact_size(vec2(70.0, 70.0), Sense::hover());
            if let Some((a, d)) = crate::ddsurround::panner(ui, r, ui.scope_id().with("dd-surpan"), ang, div) {
                set.push((SEL + T_ANGLE as u32, a));
                set.push((SEL + T_DIV as u32, d * 100.0));
            }
        });
    }
    crate::ddview::spread_bar_edit(ui, params, values, before, set);
    set.extend(rows(ui, params, values, &[SYNC, GRID, SWING, FEEDBACK, FEEDBACK_TAP, FEEDBACK_LEVEL, MIX_DRY, MIX_WET], "dd-master"));
    // the Tap pads on a MIDI controller: the controller number of each (Learn: press the button)
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        ui.label(egui::RichText::new("Tap pads on MIDI").color(look::text_dim()));
        let learn = v(params, values, PAD_LEARN).round() as u32;
        for (k, (id, name)) in [(PAD_START, "Start"), (PAD_TAP, "Tap"), (PAD_LAST, "Last Tap")].into_iter().enumerate() {
            ui.label(name);
            let mut cc = v(params, values, id);
            let (r, _) = ui.allocate_exact_size(vec2(48.0, 20.0), Sense::hover());
            ui.painter().rect_filled(r, 3.0, look::lcd_bg());
            if crate::widgets::value_slot(ui, r, ui.scope_id().with(("dd-pad-cc", k)), &mut cc, 0.0, 127.0, 0.0, 1.0, &|x| if x < 0.5 { "—".to_string() } else { format!("CC {x:.0}") }) {
                set.push((id, cc.round()));
            }
            if ui.add(egui::Button::selectable(learn == k as u32 + 1, "Learn")).on_hover_text("Press the button on the controller to assign it").clicked() {
                set.push((PAD_LEARN, if learn == k as u32 + 1 { 0.0 } else { k as f32 + 1.0 }));
            }
            ui.add_space(6.0);
        }
    });
}

// ---------------------------------------------------------------------------------------------
// Pedalboard

fn pedalboard(ui: &mut egui::Ui, params: &[Param], values: &[f32], set: &mut Vec<(u32, f32)>) {
    use lg_fx::pedalboard::*;
    let g = |id| v(params, values, id);
    let choices = pedal_choices();
    let kinds: Vec<usize> = (0..SLOTS).map(|k| g(BASE + STRIDE * k as u32).round() as usize).collect();
    let sel_id = ui.scope_id().with("pb-sel");
    let mut sel: Option<usize> = ui.data(|d| d.get_temp(sel_id));
    // the Pedal area on the left, the Pedal Browser in a column on the right
    let open_id = ui.scope_id().with("pb-browser-open");
    let mut browser_open = ui.data(|d| d.get_temp::<bool>(open_id)).unwrap_or(true);
    let full = ui.available_rect_before_wrap();
    let bw = if browser_open { 236.0 } else { 30.0 };
    let lay = egui::Layout::top_down(egui::Align::Min);
    let mut right = ui.new_child(egui::UiBuilder::new().max_rect(Rect::from_min_max(pos2(full.max.x - bw, full.min.y), full.max)).layout(lay));
    let mut left = ui.new_child(egui::UiBuilder::new().max_rect(Rect::from_min_max(full.min, pos2(full.max.x - bw - 12.0, full.max.y))).layout(lay));
    'cols: {
        // the Pedal Browser: pedal thumbnails by category; double-click adds (or replaces the selected)
        let ui = &mut right;
        if crate::pbrouter::import_mode(ui, params, values, sel, set) {
            break 'cols;
        }
        // the disclosure arrow: hides or shows the Pedal Browser
        if ui.add(egui::Button::new(if browser_open { "Pedal Browser  <" } else { ">" }).frame(false)).on_hover_text("Hide or show the Pedal Browser").clicked() {
            browser_open = !browser_open;
        }
        ui.data_mut(|d| d.insert_temp(open_id, browser_open));
        if browser_open {
        let cat_id = ui.scope_id().with("pb-cat");
        let cats = ["All", "Delay", "Distortion", "Dynamics", "Filter", "Modulation", "Pitch", "Utility"];
        let mut cat = ui.data(|d| d.get_temp::<usize>(cat_id)).unwrap_or(0);
        egui::ComboBox::from_id_salt("pb-cat-menu").selected_text(cats[cat]).show_ui(ui, |ui| {
            for (k, c) in cats.iter().enumerate() {
                ui.selectable_value(&mut cat, k, *c);
            }
        });
        ui.data_mut(|d| d.insert_temp(cat_id, cat));
        egui::ScrollArea::vertical().id_salt("pb-browser").max_height(380.0).show(ui, |ui| {
            for (ci, c) in cats.iter().enumerate().skip(1) {
                if cat != 0 && cat != ci {
                    continue;
                }
                let list: Vec<(usize, &&str)> = choices.iter().enumerate().skip(1).filter(|(_, n)| category(n) == *c).collect();
                if list.is_empty() {
                    continue;
                }
                ui.label(egui::RichText::new(*c).size(11.0).strong().color(look::text_dim()));
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = vec2(4.0, 6.0);
                    for (k, n) in list {
                let (cell, _) = ui.allocate_exact_size(vec2(68.0, 94.0), Sense::hover());
                let Some(fs) = crate::pedalface::spec(n) else { continue };
                let psz = crate::pedalface::size(fs.body);
                let sc = (64.0 / psz.x).min(76.0 / psz.y);
                let org = pos2(cell.center().x - psz.x * sc / 2.0, cell.min.y + 78.0 - psz.y * sc);
                let r = crate::pedalface::face(ui, fs, org, sc, &[], &[], ("pb-thumb", k), false, true).body;
                ui.painter().text(pos2(cell.center().x, cell.max.y - 8.0), Align2::CENTER_CENTER, lg_fx::shown(n), look::regular(9.5), look::text_dim());
                let r = r.on_hover_text(lg_fx::shown(n));
                // dragging a pedal from the Browser into the Pedal area inserts it there, or
                // replaces the pedal it is dropped on
                let drag = &r;
                if drag.dragged()
                    && let Some(pt) = ui.ctx().pointer_latest_pos()
                {
                    let lp = ui.ctx().layer_painter(egui::LayerId::new(egui::Order::Tooltip, r.id.with("ghost")));
                    lp.rect_filled(Rect::from_min_size(pt + vec2(8.0, 8.0), vec2(120.0, 20.0)), 4.0, look::accent());
                    lp.text(pt + vec2(14.0, 18.0), Align2::LEFT_CENTER, lg_fx::shown(n), look::regular(12.0), Color32::WHITE);
                }
                if drag.drag_stopped()
                    && let Some(pt) = ui.ctx().pointer_latest_pos()
                    && let Some((area, rects)) = ui.ctx().data(|d| d.get_temp::<(Rect, Vec<Rect>)>(egui::Id::new("pb-area-rects")))
                {
                    let utility = *n == "Splitter" || *n == "Mixer";
                    let used_now: Vec<usize> = (0..SLOTS).filter(|s| kinds[*s] != 0).collect();
                    match crate::pbdrop::from_browser(pt, area, &rects) {
                        crate::pbdrop::Drop::Insert(i) => {
                            if !crate::pbrouter::insert_at(params, values, k, i, set) {
                                ui.ctx().data_mut(|d| d.insert_temp(egui::Id::unique("pb-refused"), format!("A {n} can't go there")));
                            }
                        }
                        crate::pbdrop::Drop::Replace(i) if !utility && !matches!(choices[kinds[used_now[i]]], "Splitter" | "Mixer") => {
                            set.push((BASE + STRIDE * used_now[i] as u32, k as f32));
                        }
                        crate::pbdrop::Drop::Replace(i) => {
                            crate::pbrouter::insert_at(params, values, k, i, set);
                        }
                        _ => {}
                    }
                }
                if r.double_clicked() {
                    let utility = *n == "Splitter" || *n == "Mixer";
                    let target = match sel {
                        Some(s) if !utility && kinds[s] != 0 && !matches!(choices[kinds[s]], "Splitter" | "Mixer") => Some(s),
                        _ => {
                            // after the last pedal (before a Mixer at the end)
                            let last = kinds.iter().rposition(|k| *k != 0);
                            (last.map_or(0, |l| l + 1)..SLOTS).find(|s| kinds[*s] == 0)
                        }
                    };
                    if utility {
                        // a Splitter or Mixer goes where the Router's rules allow: before the
                        // selected pedal, else at the end
                        let n_used = kinds.iter().filter(|k| **k != 0).count();
                        let at = sel.map_or(n_used, |s| (0..s).filter(|k| kinds[*k] != 0).count());
                        let at = if *n == "Splitter" && at >= n_used { 0 } else { at };
                        if !crate::pbrouter::place_utility(params, values, n, at, set) {
                            ui.ctx().data_mut(|d| d.insert_temp(egui::Id::unique("pb-refused"), format!("A {n} can't go there")));
                        }
                    } else if let Some(t) = target {
                        set.push((BASE + STRIDE * t as u32, k as f32));
                    }
                }
                    }
                });
            }
        });
        ui.label(egui::RichText::new("Double-click a pedal to add it (or to replace the selected one), or drag it into the Pedal area.").size(11.0).color(look::text_dim()));
        }
        // the Pedal area: the router line above (Bus A / B), the real pedals side by side in
        // slot order, scaled to fit, each one operable
        let ui = &mut left;
        crate::pbrouter::router(ui, params, values, set);
        let used: Vec<usize> = (0..SLOTS).filter(|k| kinds[*k] != 0).collect();
        let area_top = ui.cursor().min.y;
        let mut pedal_rects: Vec<Rect> = Vec::new();
        let mut pedal_drop: Option<(usize, Pos2)> = None;
        let faces: Vec<&crate::pedalface::Spec> = used.iter().filter_map(|k| crate::pedalface::spec(choices[kinds[*k]])).collect();
        let gap = 10.0;
        let avail = ui.available_width();
        let total: f32 = faces.iter().map(|f| crate::pedalface::size(f.body).x).sum::<f32>();
        let tallest = faces.iter().map(|f| crate::pedalface::size(f.body).y).fold(0.0, f32::max);
        let scale = if faces.is_empty() { 0.5 } else { ((avail - gap * (faces.len() as f32 - 1.0) - 8.0) / total).clamp(0.12, 0.62) };
        let row_h = if faces.is_empty() { 120.0 } else { tallest * scale + 12.0 };
        let (row, _) = ui.allocate_exact_size(vec2(avail, row_h), Sense::hover());
        if faces.is_empty() {
            ui.painter().text(row.center(), Align2::CENTER_CENTER, "Drag pedals here from the Pedal Browser", look::regular(12.0), look::text_dim());
        }
        let n_before = set.len();
        let mut x = row.min.x + 4.0;
        for (i, k) in used.iter().enumerate() {
            let Some(fs) = crate::pedalface::spec(choices[kinds[*k]]) else { continue };
            let psz = crate::pedalface::size(fs.body) * scale;
            let org = pos2(x, row.min.y + 4.0 + (tallest * scale - psz.y));
            x += psz.x + gap;
            // the pedal's own parameters (ids as the pedal numbers them)
            let base = BASE + STRIDE * *k as u32;
            let (lp, lv): (Vec<Param>, Vec<f32>) = params.iter().zip(values).filter(|(p, _)| p.id >= base + 2 && p.id < base + STRIDE && p.id != base + ROUTER_MODE).map(|(p, v)| {
                let mut q = p.clone();
                q.id = p.id - base - 2;
                q.name = p.name.rsplit("— ").next().unwrap_or(p.name);
                (q, *v)
            }).unzip();
            let out = crate::pedalface::face(ui, fs, org, scale, &lp, &lv, ("pb-pedal", *k), true, false);
            set.extend(out.set.into_iter().map(|(id, v)| (id + base + 2, v)));
            let r = out.body;
            pedal_rects.push(r.rect);
            if sel == Some(*k) {
                ui.painter().rect_stroke(r.rect.expand(3.0), 6.0, Stroke::new(2.0, look::accent()), egui::StrokeKind::Outside);
            }
            ui.painter().text(pos2(r.rect.center().x, r.rect.min.y - 2.0), Align2::CENTER_BOTTOM, format!("{}", i + 1), look::regular(10.0), look::text_dim());
            // dragging a pedal left or right repositions it; dragging it down out of the
            // Pedal area removes it
            if r.dragged()
                && let Some(pt) = ui.ctx().pointer_latest_pos()
            {
                let lp = ui.ctx().layer_painter(egui::LayerId::new(egui::Order::Tooltip, r.id.with("ghost")));
                lp.rect_stroke(Rect::from_center_size(pt, r.rect.size()), 4.0, Stroke::new(1.5, look::accent()), egui::StrokeKind::Inside);
            }
            if r.drag_stopped()
                && let Some(pt) = ui.ctx().pointer_latest_pos()
            {
                pedal_drop = Some((i, pt));
            }
            if r.clicked() {
                sel = Some(*k);
            }
            r.on_hover_text(lg_fx::shown(choices[kinds[*k]])).context_menu_fit(|ui| {
                if ui.button("Remove").clicked() {
                    set.push((BASE + STRIDE * *k as u32, 0.0));
                    crate::pbrouter::after_remove(params, values, *k, set);
                    ui.close();
                }
                if i > 0 && ui.button("Move Left").clicked() {
                    swap_slots(params, values, *k, used[i - 1], set);
                    ui.close();
                }
                if i + 1 < used.len() && ui.button("Move Right").clicked() {
                    swap_slots(params, values, *k, used[i + 1], set);
                    ui.close();
                }
            });
        }
        // Macro Auto assign: the next pedal control touched on the board becomes that macro's target
        let auto_id = egui::Id::new("pb-auto-macro");
        if let Some(m) = ui.ctx().data(|d| d.get_temp::<u32>(auto_id))
            && set.len() > n_before
        {
            let target = set[n_before].0 - BASE + 1;
            set.truncate(n_before);
            set.push((MACROS + 2 * m, target as f32));
            ui.ctx().data_mut(|d| d.remove::<u32>(auto_id));
        }
        // the Pedal area's rectangle for drops (the column from the Router down, with some room)
        let col = ui.max_rect();
        let area = Rect::from_min_max(pos2(col.min.x, area_top - 64.0), pos2(col.max.x, row.max.y + 24.0));
        ui.ctx().data_mut(|d| d.insert_temp(egui::Id::new("pb-area-rects"), (area, pedal_rects.clone())));
        if let Some((from, pt)) = pedal_drop {
            match crate::pbdrop::within_area(pt, &pedal_rects, from) {
                crate::pbdrop::Drop::Move(to) => {
                    crate::pbrouter::move_pedal(params, values, from, to, set);
                }
                crate::pbdrop::Drop::Remove => {
                    let k = used[from];
                    set.push((BASE + STRIDE * k as u32, 0.0));
                    crate::pbrouter::after_remove(params, values, k, set);
                }
                _ => {}
            }
        }
        if let Some(s) = sel.filter(|s| kinds[*s] != 0) {
            let ids: Vec<u32> = params.iter().map(|p| p.id).filter(|id| *id > BASE + STRIDE * s as u32 + 1 && *id < BASE + STRIDE * (s as u32 + 1) && (*id - BASE) % STRIDE != ROUTER_MODE).collect();
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new(lg_fx::shown(choices[kinds[s]])).strong());
                // Remove Pedal, or Delete / Backspace while this window is in front and under the pointer
                let ctx = ui.ctx().clone();
                let front = ctx.memory(|m| m.areas().top_layer_id(egui::Order::Middle)) == Some(ui.layer_id())
                    && ctx.pointer_hover_pos().and_then(|q| ctx.layer_id_at(q)) == Some(ui.layer_id());
                let del_key = front && !ctx.egui_wants_keyboard_input() && ctx.input(|i| i.key_pressed(egui::Key::Delete) || i.key_pressed(egui::Key::Backspace));
                if ui.button("Remove Pedal").clicked() || del_key {
                    set.push((BASE + STRIDE * s as u32, 0.0));
                    crate::pbrouter::after_remove(params, values, s, set);
                }
            });
            egui::CollapsingHeader::new("Parameters").id_salt(("pb-sel-params", s)).show(ui, |ui| {
                let n0 = set.len();
                set.extend(rows(ui, params, values, &ids, "pb-pedal"));
                // Macro Auto assign: the next pedal parameter touched becomes that macro's target
                let auto_id = egui::Id::new("pb-auto-macro");
                if let Some(m) = ui.ctx().data(|d| d.get_temp::<u32>(auto_id))
                    && set.len() > n0
                {
                    let target = set[n0].0 - BASE + 1;
                    set.truncate(n0);
                    set.push((MACROS + 2 * m, target as f32));
                    ui.ctx().data_mut(|d| d.remove::<u32>(auto_id));
                }
            });
        }
    }
    let used_rect = left.min_rect().union(right.min_rect());
    ui.advance_cursor_after_rect(used_rect);
    ui.data_mut(|d| match sel {
        Some(s) => {
            d.insert_temp(sel_id, s);
        }
        None => {
            d.remove::<usize>(sel_id);
        }
    });
    // Macro Controls: a target ("Slot n — Pedal — Parameter") and its value
    egui::CollapsingHeader::new("Macro Controls").id_salt("pb-macros").show(ui, |ui| {
        let targets: Vec<(u32, &str)> = params.iter().filter(|p| p.id >= BASE && p.id < MACROS && (p.id - BASE) % STRIDE >= 2 && (p.id - BASE) % STRIDE != ROUTER_MODE).map(|p| (p.id - BASE + 1, p.name)).collect();
        for m in 0..8u32 {
            ui.horizontal(|ui| {
                let l = (b'A' + m as u8) as char;
                let cur = g(MACROS + 2 * m).round() as u32;
                let shown = targets.iter().find(|t| t.0 == cur).map_or("—", |t| t.1);
                egui::ComboBox::from_id_salt(("pb-mt", m)).selected_text(format!("Macro {l}: {shown}")).width(300.0).show_ui(ui, |ui| {
                    if ui.selectable_label(cur == 0, "—").clicked() {
                        set.push((MACROS + 2 * m, 0.0));
                    }
                    if ui.selectable_label(false, "Auto assign").on_hover_text("Then click a pedal parameter to map it to this macro").clicked() {
                        ui.ctx().data_mut(|d| d.insert_temp(egui::Id::new("pb-auto-macro"), m));
                    }
                    for (id, n) in &targets {
                        if ui.selectable_label(cur == *id, *n).clicked() {
                            set.push((MACROS + 2 * m, *id as f32));
                        }
                    }
                });
                if ui.ctx().data(|d| d.get_temp::<u32>(egui::Id::new("pb-auto-macro"))) == Some(m) {
                    ui.label(egui::RichText::new("Click a pedal parameter…").color(look::accent()));
                }
                let mut val = g(MACROS + 2 * m + 1);
                if ui.add(egui::Slider::new(&mut val, 0.0..=1.0).show_value(true)).changed() {
                    set.push((MACROS + 2 * m + 1, val));
                }
            });
        }
    });
}

/// Swaps two Pedalboard slots (pedal, bus and the pedal's settings).
fn swap_slots(params: &[Param], values: &[f32], a: usize, b: usize, set: &mut Vec<(u32, f32)>) {
    use lg_fx::pedalboard::*;
    let slot = |k: usize| -> Vec<(u32, f32)> { params.iter().zip(values).filter(|(p, _)| p.id >= BASE + STRIDE * k as u32 && p.id < BASE + STRIDE * (k as u32 + 1)).map(|(p, v)| (p.id - BASE - STRIDE * k as u32, *v)).collect() };
    let (sa, sb) = (slot(a), slot(b));
    // the pedals first (so their parameters exist), then their values
    for (dst, src) in [(a, &sb), (b, &sa)] {
        if let Some(kind) = src.iter().find(|x| x.0 == 0) {
            set.push((BASE + STRIDE * dst as u32, kind.1));
        }
    }
    for (dst, src) in [(a, &sb), (b, &sa)] {
        for (off, val) in src.iter().filter(|x| x.0 != 0) {
            set.push((BASE + STRIDE * dst as u32 + off, *val));
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Mastering Assistant

/// The Mastering Assistant's analysis button: Analyze before the first analysis, Reanalyze after
/// it, Reanalyze Section while a cycle is set.
fn analyze_label(analyzed: bool, cycle: bool) -> &'static str {
    match (analyzed, cycle) {
        (false, _) => "Analyze",
        (true, false) => "Reanalyze",
        (true, true) => "Reanalyze Section",
    }
}

/// A loudness bar: green up to the target, yellow above it, red over 0 dB.
fn lufs_meter(p: &egui::Painter, r: Rect, db: f32, target: f32, label: &str) {
    p.rect_filled(r, 2.0, look::group_bg());
    let f = ((db + 40.0) / 40.0).clamp(0.0, 1.0);
    let col = if db > 0.0 { look::record_red() } else if db > target { Color32::from_rgb(0xe8, 0xc0, 0x30) } else { Color32::from_rgb(0x40, 0xc0, 0x60) };
    p.rect_filled(Rect::from_min_size(r.min, vec2(r.width() * f, r.height())), 2.0, col);
    p.text(r.right_center() + vec2(6.0, 0.0), Align2::LEFT_CENTER, format!("{label} {}", if db <= -119.0 { "−∞".to_string() } else { format!("{db:.1}") }), look::regular(11.0), look::text());
}

fn mastering(ui: &mut egui::Ui, params: &[Param], values: &[f32], live: &Live, set: &mut Vec<(u32, f32)>, act: &mut Option<Action>) {
    use lg_fx::mastering::*;
    let g = |id| v(params, values, id);
    ui.horizontal(|ui| {
        let c = g(CHARACTER).round() as usize;
        egui::ComboBox::from_id_salt("ma-char").selected_text(CHARACTERS[c.min(3)]).show_ui(ui, |ui| {
            for (k, n) in CHARACTERS.iter().enumerate() {
                if ui.selectable_label(k == c, *n).clicked() {
                    set.push((CHARACTER, k as f32));
                }
            }
        });
        let analyzed = g(ANALYZED) >= 0.5;
        let cycle: bool = ui.ctx().data(|d| d.get_temp(egui::Id::unique("studio-cycle-on"))).unwrap_or(false);
        if ui.button(analyze_label(analyzed, cycle)).clicked() {
            *act = Some(Action::Reanalyze);
        }
        for (id, n) in [(BYPASS, "Bypass"), (LOUDNESS_COMP, "Loudness Compensation")] {
            let on = g(id) >= 0.5;
            if ui.add(egui::Button::selectable(on, n)).clicked() {
                set.push((id, if on { 0.0 } else { 1.0 }));
            }
        }
    });
    // spectrum + composite curve (solid) + custom EQ (dashed, three draggable points)
    let (r, p) = panel(ui, 200.0);
    let spec = live.curve("spectrum");
    curve_line(&p, r, spec, -100.0, 0.0, look::mix(look::lcd_bg(), look::text_dim(), 0.6), 1.0);
    let eq = live.curve("eq");
    curve_line(&p, r, eq, -12.0, 12.0, look::accent(), 2.0);
    p.hline(r.x_range(), r.center().y, Stroke::new(0.5, look::grid_line()));
    let fx = |f: f32| r.min.x + r.width() * ((f / 20.0).log10() / 3.0).clamp(0.0, 1.0);
    let gy = |db: f32| r.center().y - r.height() / 2.0 * (db / 12.0);
    if g(CUSTOM_EQ) >= 0.5 {
        for (k, (fid, gid)) in [(LOW_FREQ, LOW_GAIN), (MID_FREQ, MID_GAIN), (HIGH_FREQ, HIGH_GAIN)].iter().enumerate() {
            let c = pos2(fx(g(*fid)), gy(g(*gid)));
            p.circle_filled(c, 6.0, Color32::from_rgb(0x40, 0x90, 0xf0));
            let resp = ui.interact(Rect::from_center_size(c, vec2(16.0, 16.0)), ui.scope_id().with(("ma-pt", k)), Sense::drag());
            if let Some(pp) = resp.interact_pointer_pos().filter(|_| resp.dragged()) {
                let f = 20.0 * 1000f32.powf(((pp.x - r.min.x) / r.width()).clamp(0.0, 1.0));
                let gn = ((r.center().y - pp.y) / (r.height() / 2.0) * 12.0).clamp(-6.0, 6.0);
                set.push((*fid, f));
                set.push((*gid, gn));
            }
        }
    }
    // meters
    let (mr, mp) = panel(ui, 110.0);
    let row = |k: usize| Rect::from_min_size(pos2(mr.min.x + 10.0, mr.min.y + 8.0 + 16.0 * k as f32), vec2(mr.width() * 0.55, 10.0));
    meter(&mp, row(0), live.get("True Peak").unwrap_or(-120.0), -40.0, 3.0, "True Peak (dBTP)");
    let max_at = row(0).right_center() + vec2(140.0, 0.0);
    mp.text(max_at, Align2::LEFT_CENTER, format!("max {:.1}", live.get("True Peak Max").unwrap_or(-120.0)), look::regular(11.0), look::text_dim());
    // clicking the max value clears it
    if ui.interact(Rect::from_min_size(max_at - vec2(0.0, 8.0), vec2(70.0, 16.0)), ui.scope_id().with("ma-tp-max"), Sense::click()).on_hover_text("Click to clear the maximum").clicked() {
        set.push((TP_RESET, 1.0));
    }
    let target = -14.0 + g(LOUDNESS);
    lufs_meter(&mp, row(1), live.get("Momentary").unwrap_or(-120.0), target, "M (LUFS)");
    lufs_meter(&mp, row(2), live.get("Short-Term").unwrap_or(-120.0), target, "S (LUFS)");
    lufs_meter(&mp, row(3), live.get("Integrated").unwrap_or(-120.0), target, "I (LUFS)");
    mp.text(row(4).left_center(), Align2::LEFT_CENTER, format!("LU Range {:.1}   Loudness gain {:+.1} dB", live.get("LU Range").unwrap_or(0.0), live.get("Loudness Gain").unwrap_or(0.0)), look::regular(11.0), look::text());
    let corr = live.get("Correlation").unwrap_or(1.0);
    let cr = Rect::from_min_size(pos2(mr.min.x + 10.0, mr.max.y - 18.0), vec2(mr.width() * 0.55, 10.0));
    mp.rect_filled(cr, 2.0, look::group_bg());
    mp.circle_filled(pos2(cr.center().x + cr.width() / 2.0 * corr, cr.center().y), 5.0, if corr < 0.0 { look::record_red() } else { Color32::from_rgb(0x40, 0xc0, 0x60) });
    mp.text(cr.right_center() + vec2(6.0, 0.0), Align2::LEFT_CENTER, format!("Correlation {corr:+.2}"), look::regular(11.0), look::text());
    ui.horizontal(|ui| {
        let running = g(METER_RUNNING) >= 0.5;
        if ui.button(if running { "Pause" } else { "Start" }).clicked() {
            set.push((METER_RUNNING, if running { 0.0 } else { 1.0 }));
        }
        if ui.button("Reset").clicked() {
            set.push((METER_RESET, 1.0));
        }
    });
    set.extend(rows(ui, params, values, &[AUTO_EQ, LOUDNESS, EXCITE, WIDTH, CUSTOM_EQ, LOW_FREQ, LOW_GAIN, MID_FREQ, MID_GAIN, HIGH_FREQ, HIGH_GAIN], "ma-rows"));
}

// ---------------------------------------------------------------------------------------------
// Space Designer

fn space(ui: &mut egui::Ui, params: &[Param], values: &[f32], live: &Live, set: &mut Vec<(u32, f32)>, act: &mut Option<Action>) {
    use lg_fx::space_convolver::*;
    let g = |id| v(params, values, id);
    let view_key = ui.scope_id().with("sd-view");
    let bez_key = ui.scope_id().with("sd-bezier");
    let mut view = ui.data(|d| d.get_temp::<usize>(view_key)).unwrap_or(0);
    ui.horizontal(|ui| {
        let sampled = g(IR_MODE) >= 0.5;
        if ui.add(egui::Button::selectable(!sampled, "Synthesized IR")).clicked() {
            set.push((IR_MODE, 0.0));
            // each click makes a new random IR with slightly different reflections
            let seed = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(1, |d| d.subsec_nanos() % 1_000_000);
            set.push((SEED, seed as f32));
        }
        if ui.add(egui::Button::selectable(sampled, "Sampled IR")).clicked() {
            set.push((IR_MODE, 1.0));
        }
        if ui.button("Load IR…").clicked() {
            *act = Some(Action::LoadIr(false));
        }
        // the Action pop-up menu at the top right of the global parameters
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.menu_button_fit("Action", |ui| {
                // feature toggle: curve-shape handles on the envelope in the main display
                let mut bez = ui.data(|d| d.get_temp::<bool>(bez_key)).unwrap_or(false);
                if ui.checkbox(&mut bez, "Show Bezier Handles").changed() {
                    ui.data_mut(|d| d.insert_temp(bez_key, bez));
                }
                ui.separator();
                if ui.button("Reset Selected Envelope").clicked() {
                    set.extend(defaults_of(&view_params(view.min(2))));
                    ui.close();
                }
                if ui.button("Reset All Envelopes").clicked() {
                    set.extend(init_envelopes());
                    ui.close();
                }
                if ui.button("Reset EQ").clicked() {
                    set.extend(defaults_of(&view_params(3)));
                    ui.close();
                }
            });
        });
    });
    // the display mode bar: Volume Env, Filter Env, Density Env (Synthesized IR) or the IR
    // Sample pop-up (Sampled IR), Output EQ; each with its On/Off switch, the clicked one in front
    let sampled = g(IR_MODE) >= 0.5;
    if sampled && view == 2 {
        view = 0;
    }
    ui.horizontal(|ui| {
        for k in 0..4 {
            if k == 2 && sampled {
                ui.label(egui::RichText::new("IR Sample").color(look::text_dim()));
                let irs = user_irs();
                let cur = g(SAMPLED_IR).round() as usize;
                let cur_path = if cur == 0 { None } else { irs.get(cur - 1).cloned() };
                let shown = match (&cur_path, cur) {
                    (_, 0) => "No impulse response".to_string(),
                    (Some(p), _) => p.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default(),
                    (None, _) => "(missing)".into(),
                };
                egui::ComboBox::from_id_salt("sd-ir").selected_text(shown).width(220.0).show_ui(ui, |ui| {
                    if ui.button("Load IR…").clicked() {
                        *act = Some(Action::LoadIr(false));
                    }
                    // Load IR & Init: loads an IR and puts every envelope back to its defaults
                    if ui.button("Load IR & Init…").clicked() {
                        *act = Some(Action::LoadIr(true));
                    }
                    if ui.add_enabled(cur_path.is_some(), egui::Button::new("Show in Finder")).clicked() {
                        if let Some(dir) = cur_path.as_ref().and_then(|p| p.parent()) {
                            let _ = std::process::Command::new("xdg-open").arg(dir).stdin(std::process::Stdio::null()).spawn();
                        }
                    }
                    ui.separator();
                    for (k, p) in irs.iter().enumerate() {
                        let n = p.file_stem().unwrap_or_default().to_string_lossy().into_owned();
                        if ui.selectable_label(cur == k + 1, n).clicked() {
                            set.push((SAMPLED_IR, (k + 1) as f32));
                            set.push((IR_MODE, 1.0));
                        }
                    }
                });
                // the IR Format display: the loaded sampled IR's channel format
                if let Some(p) = &cur_path {
                    let fid = ui.id().with(("sd-irfmt", p.clone()));
                    let fmt = match ui.data(|d| d.get_temp::<&'static str>(fid)) {
                        Some(f) => f,
                        None => {
                            let f = ir_format(p);
                            ui.data_mut(|d| d.insert_temp(fid, f));
                            f
                        }
                    };
                    ui.label(egui::RichText::new(fmt).color(look::text_dim()));
                }
                ui.add_space(6.0);
                continue;
            }
            let sw = view_switch(k);
            let mut on = g(sw) >= 0.5;
            if ui.checkbox(&mut on, "").on_hover_text(format!("{} On/Off", VIEWS[k])).changed() {
                set.push((sw, if on { 1.0 } else { 0.0 }));
            }
            if ui.add(egui::Button::selectable(view == k, VIEWS[k])).clicked() {
                view = k;
            }
            ui.add_space(6.0);
        }
    });
    ui.data_mut(|d| d.insert_temp(view_key, view));
    if view == 3 {
        space_eq(ui, &g, set);
    } else {
        let bezier = ui.data(|d| d.get_temp::<bool>(bez_key)).unwrap_or(false);
        space_envelopes(ui, &g, live, view, sampled, bezier, set);
    }
    // the parameter bar: the selected view's values (editing one moves its node, and dragging a
    // node changes them), then the global parameters
    let ids: Vec<u32> = params
        .iter()
        .map(|p| p.id)
        .filter(|id| *id != IR_MODE && *id != SAMPLED_IR && view_of(*id).is_none_or(|v| v == view))
        // Q of bands 1 and 6 only at 12 dB/Oct
        .filter(|id| !((*id == EQ_BASE + 2 && g(EQ_BASE + 1).round() != 1.0) || (*id == EQ_BASE + 17 && g(EQ_BASE + 16).round() != 1.0)))
        .collect();
    // (numeric fields in bars: drag vertically or double-click to type; IR Offset first among the globals)
    let (vb, gb) = (crate::spacebar::view_bar_ids(&ids, view), crate::spacebar::global_bar_ids(&ids));
    set.extend(crate::spacebar::bar(ui, params, values, &vb, &format!("{} parameters", VIEWS[view]), "sd-view"));
    set.extend(crate::spacebar::bar(ui, params, values, &gb, "Global parameters", "sd-global"));
}

/// Command-drag keeps a drag to the direction it started in: 0 free, 1 horizontal, 2 vertical.
fn drag_axis(ui: &egui::Ui, resp: &egui::Response, key: egui::Id) -> u8 {
    if resp.drag_started() {
        ui.data_mut(|d| d.remove::<u8>(key));
    }
    if !ui.input(|i| i.modifiers.command) {
        return 0;
    }
    if let Some(a) = ui.data(|d| d.get_temp::<u8>(key)) {
        return a;
    }
    let t = resp.drag_delta() + ui.input(|i| i.pointer.press_origin().zip(i.pointer.interact_pos()).map_or(egui::Vec2::ZERO, |(a, b)| b - a));
    if t.length() < 3.0 {
        return 0;
    }
    let a = if t.x.abs() >= t.y.abs() { 1 } else { 2 };
    ui.data_mut(|d| d.insert_temp(key, a));
    a
}

/// The main display in an envelope view: the IR, the active envelopes (the selected one in
/// front) and its nodes, large solid circles that drag in the directions they have (some set
/// two fields at once: e.g. Decay / End Level).
fn space_envelopes(ui: &mut egui::Ui, g: &dyn Fn(u32) -> f32, live: &Live, view: usize, sampled: bool, bezier: bool, set: &mut Vec<(u32, f32)>) {
    use lg_fx::space_convolver::*;
    let (r, p) = panel(ui, 140.0);
    let ir = live.curve("ir");
    let peak = ir.iter().fold(1e-9f32, |m, v| m.max(*v));
    let pts: Vec<f32> = ir.iter().map(|v| v / peak).collect();
    curve_line(&p, r, &pts, 0.0, 1.0, look::text_dim(), 1.0);
    let mut order: Vec<usize> = (0..3).filter(|k| *k != view && !(sampled && *k == 2) && g(view_switch(*k)) >= 0.5).collect();
    let shown = g(view_switch(view)) >= 0.5;
    if shown {
        order.push(view);
    }
    for k in order {
        let c = envelope_curve(g, k, 120);
        let col = if k == view { look::accent() } else { look::accent().gamma_multiply(0.35) };
        curve_line(&p, r, &c, 0.0, 1.0, col, if k == view { 2.0 } else { 1.2 });
    }
    p.text(r.right_top() + vec2(-8.0, 6.0), Align2::RIGHT_TOP, format!("{:.2} s", live.get("IR Length").unwrap_or(0.0)), look::regular(11.0), look::text());
    if !shown {
        return;
    }
    let at = |n: &Node| pos2(r.min.x + r.width() * n.t.clamp(0.0, 1.0), r.max.y - r.height() * n.level.clamp(0.0, 1.0));
    let drag_key = ui.id().with(("sd-node", view));
    let held = ui.data(|d| d.get_temp::<usize>(drag_key));
    let nodes = nodes(g, view);
    for (k, n) in nodes.iter().enumerate() {
        let c = at(n);
        let resp = ui.interact(Rect::from_center_size(c, vec2(16.0, 16.0)), ui.id().with(("sd-n", view, k)), Sense::drag());
        let hot = resp.hovered() || resp.dragged() || held == Some(k);
        p.circle_filled(c, if hot { 6.5 } else { 5.0 }, look::accent());
        if resp.hovered() {
            let icon = match (n.h.is_some(), n.v.is_some()) {
                (true, true) => egui::CursorIcon::Move,
                (true, false) => egui::CursorIcon::ResizeHorizontal,
                _ => egui::CursorIcon::ResizeVertical,
            };
            ui.ctx().set_cursor_icon(icon);
        }
        if resp.drag_started() {
            ui.data_mut(|d| d.insert_temp(drag_key, k));
        }
        if resp.dragged() {
            if let Some(q) = resp.interact_pointer_pos() {
                let axis = drag_axis(ui, &resp, ui.id().with(("sd-axis", view)));
                let t = (q.x - r.min.x) / r.width();
                let l = (r.max.y - q.y) / r.height();
                set.extend(drag_node(n, t, l, axis));
            }
        }
        if resp.drag_stopped() {
            ui.data_mut(|d| d.remove::<usize>(drag_key));
        }
    }
    // Bezier handles (Action > Show Bezier Handles): a hollow circle on each phase's curve; drag it
    // (vertically for linear / exponential / logarithmic, far sideways for S) to reshape the phase
    if bezier && view < 2 && nodes.len() == 3 {
        let sids = if view == 0 { [SHAPE_VA, DECAY_EXP] } else { [SHAPE_FA, SHAPE_FD] };
        for (ph, sid) in sids.iter().enumerate() {
            let tm = (nodes[ph].t + nodes[ph + 1].t) * 0.5;
            let mid = |gg: &dyn Fn(u32) -> f32| envelope_curve(gg, view, 121)[(tm * 120.0).round().clamp(0.0, 120.0) as usize];
            let c = pos2(r.min.x + r.width() * tm.clamp(0.0, 1.0), r.max.y - r.height() * mid(g).clamp(0.0, 1.0));
            p.circle_filled(c, 5.0, look::lcd_bg());
            p.circle_stroke(c, 5.0, Stroke::new(1.5, look::accent()));
            let resp = ui.interact(Rect::from_center_size(c, vec2(20.0, 20.0)), ui.id().with(("sd-bz", view, ph)), Sense::drag());
            if resp.hovered() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::Grab);
            }
            if let (true, Some(q)) = (resp.dragged(), resp.interact_pointer_pos()) {
                let x0 = r.min.x + r.width() * tm;
                let want = (r.max.y - q.y) / r.height();
                let kind = if (q.x - x0).abs() > 30.0 {
                    3
                } else {
                    (0..3usize).min_by(|a, b| {
                        let da = (mid(&|id| if id == *sid { *a as f32 } else { g(id) }) - want).abs();
                        let db = (mid(&|id| if id == *sid { *b as f32 } else { g(id) }) - want).abs();
                        da.total_cmp(&db)
                    }).unwrap_or(0)
                };
                if kind != g(*sid).round() as usize {
                    set.push((*sid, kind as f32));
                }
            }
        }
    }
}

/// Output EQ band colours: 1 red, 2 orange, 3 green, 4 blue, 5 purple, 6 pink.
const SD_EQ_COLS: [Color32; 6] = [Color32::from_rgb(0xe0, 0x4a, 0x3f), Color32::from_rgb(0xec, 0x8f, 0x2e), Color32::from_rgb(0x5b, 0xc2, 0x4a), Color32::from_rgb(0x3d, 0x8b, 0xf0), Color32::from_rgb(0xa0, 0x5c, 0xe0), Color32::from_rgb(0xe8, 0x6a, 0xb8)];

/// The six-band Output EQ in the main display: band buttons in the band colours above it, the
/// curve with each band's own curve and node. Drag a node or band area horizontally for
/// frequency, vertically for gain (bands 2-5) or Q (bands 1 and 6 at 12 dB/Oct);
/// Command-Option-drag vertically for Q of bands 2-5; Command-drag keeps to one direction; a
/// vertical scroll (two-finger swipe) changes the selected band's Q. A click on a node selects
/// its band, a click on the background outside a band deselects.
fn space_eq(ui: &mut egui::Ui, g: &dyn Fn(u32) -> f32, set: &mut Vec<(u32, f32)>) {
    use lg_fx::space_convolver::*;
    const NAMES: [&str; 6] = ["High Pass", "Low Shelf", "Parametric", "Parametric", "High Shelf", "Low Pass"];
    let sel_key = ui.id().with("sd-eq-sel");
    let mut sel = ui.data(|d| d.get_temp::<Option<usize>>(sel_key)).flatten();
    ui.horizontal(|ui| {
        for b in 0..6 {
            let txt = egui::RichText::new(format!("{} {}", b + 1, NAMES[b])).color(SD_EQ_COLS[b]).size(11.0);
            if ui.add(egui::Button::selectable(sel == Some(b), txt)).clicked() {
                sel = Some(b);
            }
        }
    });
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 140.0), Sense::click());
    let p = ui.painter().clone();
    p.rect_filled(r, 6.0, look::lcd_bg());
    let (lo, hi) = ((20.0f32).ln(), (20000.0f32).ln());
    let fx = |f: f32| r.min.x + r.width() * ((f.max(20.0).ln() - lo) / (hi - lo));
    let xf = |x: f32| ((x - r.min.x) / r.width() * (hi - lo) + lo).exp().clamp(20.0, 20000.0);
    let gy = |db: f32| r.center().y - r.height() * 0.5 * (db / 24.0).clamp(-1.0, 1.0);
    let yg = |y: f32| ((r.center().y - y) / (r.height() * 0.5) * 24.0).clamp(-24.0, 24.0);
    // the grid: dB lines and frequency lines, labelled
    let grid = look::text_dim().gamma_multiply(0.25);
    for db in [-12.0f32, 0.0, 12.0] {
        p.line_segment([pos2(r.min.x, gy(db)), pos2(r.max.x, gy(db))], Stroke::new(1.0, grid));
        p.text(pos2(r.min.x + 4.0, gy(db) - 1.0), Align2::LEFT_BOTTOM, format!("{db:+.0}").replace("+0", "0"), look::regular(9.0), look::text_dim());
    }
    for (f, l) in [(100.0f32, "100"), (1000.0, "1k"), (10000.0, "10k")] {
        p.line_segment([pos2(fx(f), r.min.y), pos2(fx(f), r.max.y)], Stroke::new(1.0, grid));
        p.text(pos2(fx(f) + 3.0, r.max.y - 2.0), Align2::LEFT_BOTTOM, l, look::regular(9.0), look::text_dim());
    }
    let freqs: Vec<f32> = (0..160).map(|i| xf(r.min.x + r.width() * i as f32 / 159.0)).collect();
    let line = |ys: &[f32]| -> Vec<Pos2> { ys.iter().enumerate().map(|(i, y)| pos2(r.min.x + r.width() * i as f32 / 159.0, gy(*y))).collect() };
    let pointer = ui.input(|i| i.pointer.hover_pos()).filter(|q| r.contains(*q));
    // the band under the pointer: the nearest node in frequency
    let node = |b: usize| pos2(fx(g(EQ_BASE + 3 * b as u32)), if b == 0 || b == 5 { gy(0.0) } else { gy(g(EQ_BASE + 3 * b as u32 + 1)) });
    let near = |q: Pos2| (0..6).map(|b| (b, (node(b).x - q.x).abs())).filter(|(_, d)| *d < 36.0).min_by(|a, b| a.1.total_cmp(&b.1)).map(|x| x.0);
    let hot = pointer.and_then(near);
    let on = g(EQ_ON) >= 0.5;
    for b in 0..6 {
        let ys = eq_response_db(g, 48000.0, &freqs, Some(b));
        let col = SD_EQ_COLS[b].gamma_multiply(if hot == Some(b) || sel == Some(b) { 0.9 } else { 0.45 });
        p.add(egui::Shape::line(line(&ys), Stroke::new(if hot == Some(b) { 1.6 } else { 1.0 }, col)));
    }
    let total = eq_response_db(g, 48000.0, &freqs, None);
    p.add(egui::Shape::line(line(&total), Stroke::new(2.0, if on { look::text() } else { look::text_dim() })));
    for b in 0..6 {
        let c = node(b);
        p.circle_filled(c, if sel == Some(b) || hot == Some(b) { 6.0 } else { 4.5 }, SD_EQ_COLS[b]);
    }
    let resp = ui.interact(r, ui.id().with("sd-eq-area"), Sense::click_and_drag());
    let drag_key = ui.id().with("sd-eq-drag");
    if resp.drag_started() {
        let b = ui.input(|i| i.pointer.press_origin()).and_then(near);
        ui.data_mut(|d| d.insert_temp(drag_key, b));
        if b.is_some() {
            sel = b;
        }
    }
    if resp.clicked() {
        sel = resp.interact_pointer_pos().and_then(near);
    }
    let dragging = ui.data(|d| d.get_temp::<Option<usize>>(drag_key)).flatten();
    if let (true, Some(b), Some(q)) = (resp.dragged(), dragging, resp.interact_pointer_pos()) {
        let id = EQ_BASE + 3 * b as u32;
        let axis = drag_axis(ui, &resp, ui.id().with("sd-eq-axis"));
        let (cmd, alt) = ui.input(|i| (i.modifiers.command, i.modifiers.alt));
        let q_drag = (b == 0 || b == 5) || (cmd && alt);
        if axis != 2 && !(cmd && alt) {
            set.push((id, xf(q.x)));
        }
        if axis != 1 {
            if q_drag {
                if b == 0 || b == 5 {
                    if g(id + 1).round() == 1.0 {
                        set.push((id + 2, (g(id + 2) * (1.0 - resp.drag_delta().y * 0.01)).clamp(0.1, 10.0)));
                    }
                } else {
                    set.push((id + 2, (g(id + 2) * (1.0 - resp.drag_delta().y * 0.01)).clamp(0.1, 10.0)));
                }
            } else {
                set.push((id + 1, yg(q.y)));
            }
        }
        if !on {
            set.push((EQ_ON, 1.0));
        }
    }
    if resp.drag_stopped() {
        ui.data_mut(|d| d.remove::<Option<usize>>(drag_key));
    }
    // a vertical scroll / two-finger swipe over the display: Q of the selected band
    if let (Some(b), true) = (sel, resp.hovered()) {
        let dy = ui.input(|i| i.smooth_scroll_delta.y);
        if dy.abs() > 0.1 {
            let id = EQ_BASE + 3 * b as u32;
            if !(b == 0 || b == 5) || g(id + 1).round() == 1.0 {
                set.push((id + 2, (g(id + 2) * (1.0 + dy * 0.005)).clamp(0.1, 10.0)));
            }
        }
    }
    ui.data_mut(|d| d.insert_temp(sel_key, sel));
}

// ---------------------------------------------------------------------------------------------
// Match EQ

// ---------------------------------------------------------------------------------------------
// Pitch Correction

/// DeEsser 2: the Detection meter (with the Threshold handle and the Detection max field) and
/// the Reduction meter (with the Max Reduction handle and the Reduction max field); blue while
/// nothing is processed, yellow while it is. Click a max field to reset it.
fn deesser(ui: &mut egui::Ui, params: &[Param], values: &[f32], live: &Live, set: &mut Vec<(u32, f32)>) {
    const MAX_RED: u32 = 0;
    const THRESH: u32 = 1;
    let g = |id| v(params, values, id);
    let det = live.get("Detection").unwrap_or(-96.0);
    let red = live.get("Reduction").unwrap_or(0.0);
    let processing = live.get("Processing").unwrap_or(0.0) >= 0.5;
    let col = if processing { Color32::from_rgb(0xf2, 0xc4, 0x2c) } else { Color32::from_rgb(0x3d, 0x8b, 0xf0) };
    let max_id = ui.scope_id().with("de-max");
    let (mut det_max, mut red_max) = ui.data(|d| d.get_temp::<(f32, f32)>(max_id)).unwrap_or((-96.0, 0.0));
    det_max = det_max.max(det);
    red_max = red_max.max(red);
    let (area, _) = ui.allocate_exact_size(vec2(ui.available_width(), 200.0), Sense::hover());
    let p = ui.painter().clone();
    p.rect_filled(area, 6.0, look::lcd_bg());
    // (meter, label, value, max, range lo..hi, the handle's parameter and its value)
    let meters = [("Detection", det, det_max, -60.0f32, 0.0f32, THRESH, g(THRESH)), ("Reduction", red, red_max, 0.0, 40.0, MAX_RED, g(MAX_RED))];
    for (k, (label, val, mx, lo, hi, pid, pv)) in meters.into_iter().enumerate() {
        let cx = area.center().x + if k == 0 { -70.0 } else { 70.0 };
        let field = Rect::from_center_size(pos2(cx, area.min.y + 20.0), vec2(64.0, 18.0));
        p.rect_filled(field, 3.0, look::group_bg());
        let shown = if k == 0 && mx <= -95.0 { "-inf".to_string() } else { format!("{mx:.1}") };
        p.text(field.center(), Align2::CENTER_CENTER, shown, look::regular(11.0), look::text());
        if ui.interact(field, ui.scope_id().with(("de-maxf", k)), Sense::click()).clicked() {
            if k == 0 {
                det_max = -96.0;
            } else {
                red_max = 0.0;
            }
        }
        let bar = Rect::from_min_max(pos2(cx - 9.0, area.min.y + 36.0), pos2(cx + 9.0, area.max.y - 26.0));
        p.rect_filled(bar, 2.0, Color32::from_gray(24));
        let frac = |x: f32| ((x - lo) / (hi - lo)).clamp(0.0, 1.0);
        // Detection fills up from the bottom; Reduction hangs down from the top
        let f = frac(val);
        let fill = if k == 0 { Rect::from_min_max(pos2(bar.min.x, bar.max.y - bar.height() * f), bar.max) } else { Rect::from_min_max(bar.min, pos2(bar.max.x, bar.min.y + bar.height() * f)) };
        p.rect_filled(fill, 2.0, col);
        // the slider beside the meter: Threshold / Max Reduction
        let hy = if k == 0 { bar.max.y - bar.height() * frac(pv) } else { bar.min.y + bar.height() * frac(pv) };
        let tri = vec![pos2(bar.max.x + 2.0, hy), pos2(bar.max.x + 12.0, hy - 6.0), pos2(bar.max.x + 12.0, hy + 6.0)];
        p.add(egui::Shape::convex_polygon(tri, look::text(), egui::Stroke::NONE));
        let grab = Rect::from_min_max(pos2(bar.min.x, bar.min.y - 6.0), pos2(bar.max.x + 16.0, bar.max.y + 6.0));
        let resp = ui.interact(grab, ui.scope_id().with(("de-slider", k)), Sense::click_and_drag());
        if let (true, Some(q)) = (resp.dragged() || resp.clicked(), resp.interact_pointer_pos()) {
            let t = ((bar.max.y - q.y) / bar.height()).clamp(0.0, 1.0);
            let nv = if k == 0 { lo + t * (hi - lo) } else { lo + (1.0 - t) * (hi - lo) };
            set.push((pid, nv));
        }
        let mut sv = pv;
        if crate::finescroll::apply(ui, &resp, &mut sv, lo.min(hi), lo.max(hi)) {
            set.push((pid, sv));
        }
        p.text(pos2(cx, area.max.y - 12.0), Align2::CENTER_CENTER, label, look::regular(11.0), look::text_dim());
    }
    ui.data_mut(|d| d.insert_temp(max_id, (det_max, red_max)));
    let ids: Vec<u32> = params.iter().map(|p| p.id).collect();
    set.extend(rows(ui, params, values, &ids, "de-rows"));
    ui.ctx().request_repaint_after(std::time::Duration::from_millis(40));
}

/// Vintage Tube EQ: the upper unit (the program EQ: its In/Out, low and high boost / cut) above
/// the lower unit (the mid EQ: its In/Out, Low Peak, Dip, High Peak), then the output stage.
pub const TUBE_UNITS: [(&str, &[u32]); 3] = [("Upper Unit", &[1, 2, 3, 4, 5, 9, 8, 7, 6]), ("Lower Unit", &[11, 12, 13, 14, 15, 16, 17, 18]), ("Output", &[21, 22, 19, 20])];

fn tube_eq(ui: &mut egui::Ui, params: &[Param], values: &[f32], set: &mut Vec<(u32, f32)>) {
    for (name, ids) in TUBE_UNITS {
        egui::Frame::group(ui.style()).fill(look::group_bg()).corner_radius(6.0).show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.label(egui::RichText::new(name).size(12.0).strong().color(look::text()));
            set.extend(rows(ui, params, values, ids, name));
        });
        ui.add_space(6.0);
    }
}

fn pitch_correction(ui: &mut egui::Ui, params: &[Param], values: &[f32], live: &Live, set: &mut Vec<(u32, f32)>) {
    use lg_fx::pitchfx::{PC_BYPASS, PC_USE};
    let g = |id| v(params, values, id);
    let kb_id = ui.scope_id().with("pc-kb");
    let mut bypass_mode = ui.data(|d| d.get_temp::<bool>(kb_id)).unwrap_or(false);
    ui.horizontal(|ui| {
        if ui.add(egui::Button::selectable(!bypass_mode, "Edit Scale")).clicked() {
            bypass_mode = false;
        }
        if ui.add(egui::Button::selectable(bypass_mode, "Bypass Notes")).clicked() {
            bypass_mode = true;
        }
    });
    ui.data_mut(|d| d.insert_temp(kb_id, bypass_mode));
    // Show Pitch: light the input's pitch, or the corrected (output) pitch, on the keyboard
    let show_id = ui.scope_id().with("pc-show");
    let mut show_out = ui.data(|d| d.get_temp::<bool>(show_id)).unwrap_or(false);
    ui.horizontal(|ui| {
        ui.label(egui::RichText::new("Show Pitch").color(look::text_dim()));
        if ui.add(egui::Button::selectable(!show_out, "Input")).clicked() {
            show_out = false;
        }
        if ui.add(egui::Button::selectable(show_out, "Output")).clicked() {
            show_out = true;
        }
    });
    ui.data_mut(|d| d.insert_temp(show_id, show_out));
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width().min(420.0), 70.0), Sense::hover());
    let p = ui.painter().clone();
    let white = [0usize, 2, 4, 5, 7, 9, 11];
    let ww = r.width() / 7.0;
    let input = live.get("Input Pitch").map(|n| if show_out { n + live.get("Correction").unwrap_or(0.0) / 100.0 } else { n }).map(|n| (n.round() as i32).rem_euclid(12) as usize);
    let mut keys: Vec<(usize, Rect)> = white.iter().enumerate().map(|(i, pc)| (*pc, Rect::from_min_size(pos2(r.min.x + i as f32 * ww, r.min.y), vec2(ww - 1.0, r.height())))).collect();
    for (i, pc) in [1usize, 3, 6, 8, 10].iter().enumerate() {
        let at = [1.0, 2.0, 4.0, 5.0, 6.0][i];
        keys.push((*pc, Rect::from_min_size(pos2(r.min.x + at * ww - ww * 0.3, r.min.y), vec2(ww * 0.6, r.height() * 0.6))));
    }
    // the chosen scale's notes (after any exclusions) are lit green
    let user: [bool; 12] = std::array::from_fn(|k| g(lg_fx::pitchfx::USER_NOTES + k as u32) >= 0.5);
    let notes = lg_fx::pitchfx::scale_notes((g(1000) as usize).min(11), g(1001) as usize, &user);
    let grid: [bool; 12] = std::array::from_fn(|k| notes[k] && g(PC_USE + k as u32) >= 0.5);
    for (pc, kr) in &keys {
        let black = [1, 3, 6, 8, 10].contains(pc);
        let excluded = !grid[*pc];
        let byp = g(PC_BYPASS + *pc as u32) >= 0.5;
        let mut fill = if black { Color32::from_gray(30) } else { Color32::from_gray(230) };
        if excluded {
            fill = look::mix(fill, Color32::from_gray(110), 0.6);
        }
        if grid[*pc] {
            fill = look::mix(fill, Color32::from_rgb(0x4c, 0xd9, 0x64), 0.6);
        }
        if byp {
            fill = look::mix(fill, Color32::from_rgb(242, 148, 46), 0.65);
        }
        if input == Some(*pc) {
            fill = look::mix(fill, look::accent(), 0.6);
        }
        p.rect_filled(*kr, 2.0, fill);
        if ui.interact(*kr, ui.scope_id().with(("pc-key", *pc)), Sense::click()).clicked() {
            if bypass_mode {
                let id = PC_BYPASS + *pc as u32;
                set.push((id, if g(id) >= 0.5 { 0.0 } else { 1.0 }));
            } else {
                // Edit Scale: the click changes the chosen scale; the result overwrites the user scale
                let new = lg_fx::pitchfx::click_note(&grid, *pc);
                for (k, on) in new.iter().enumerate() {
                    set.push((lg_fx::pitchfx::USER_NOTES + k as u32, *on as u8 as f32));
                    set.push((PC_USE + k as u32, 1.0));
                }
                set.push((1001, lg_fx::pitchfx::USER_SCALE as f32));
            }
        }
    }
    // the Correction display: the amount of pitch change, a marker for the long-term average
    let (cr, _) = ui.allocate_exact_size(vec2(ui.available_width().min(420.0), 18.0), Sense::hover());
    let corr = live.get("Correction").unwrap_or(0.0);
    let avg = live.get("Average Correction").unwrap_or(0.0);
    let xo = |c: f32| cr.center().x + (c / 100.0).clamp(-1.0, 1.0) * cr.width() * 0.5;
    p.rect_filled(cr, 3.0, look::lcd_bg());
    p.line_segment([pos2(cr.center().x, cr.min.y), pos2(cr.center().x, cr.max.y)], Stroke::new(1.0, Color32::from_white_alpha(40)));
    p.rect_filled(Rect::from_x_y_ranges(cr.center().x.min(xo(corr))..=cr.center().x.max(xo(corr)), cr.min.y + 4.0..=cr.max.y - 4.0), 1.0, look::accent());
    p.rect_filled(Rect::from_center_size(pos2(xo(avg), cr.center().y), vec2(3.0, cr.height())), 1.0, Color32::from_rgb(0xe8, 0xc0, 0x30));
    ui.label(format!("Correction: {:+.0} cents (average {:+.0})", corr, avg));
    let ids: Vec<u32> = params.iter().map(|p| p.id).filter(|id| !lg_fx::pitchfx::pc_note_flag(*id)).collect();
    set.extend(rows(ui, params, values, &ids, "pc-rows"));
}

// ---------------------------------------------------------------------------------------------
// Meters

// ---------------------------------------------------------------------------------------------
// actions

/// Runs a view's action; parameters to set on the effect.
pub fn run_action(app: &mut App, slot: (usize, usize), name: &str, a: Action) -> Vec<(u32, f32)> {
    match a {
        Action::Ping => {
            if let Ok(mut e) = app.engine.lock() {
                e.set_effect_param(crate::mixer::fx_strip(slot.0), slot.1, lg_fx::io_util::PING, 1.0);
            }
            Vec::new()
        }
        Action::AutoSample | Action::AutoSampleCancel | Action::PlayKey(..) => {
            if let Some((_, params, values)) = crate::pluginwin::effect_state_pub(app, slot.0, slot.1) {
                crate::autosampler::run_action(app, slot.0, a, &params, &values);
            }
            Vec::new()
        }
        Action::Reanalyze => {
            // the mix as it plays (the cycle if set, else the whole project), without the
            // Stereo Out's own effects
            let (tracks, sf) = match app.engine.lock() {
                Ok(e) => (e.tracks.clone(), e.soundfont.clone()),
                Err(_) => return Vec::new(),
            };
            let Some(p) = app.project.as_ref() else { return Vec::new() };
            let (tempo, map) = (p.tempo, p.tempo_map.clone());
            let end = p.tracks.iter().flat_map(|t| t.regions.iter().map(|r| r.start + r.length)).max().unwrap_or(0);
            let (from, to) = if app.cycle_on() { app.cycle } else { (0, end) };
            if to <= from {
                app.tell("Nothing to analyze: the project is empty");
                return Vec::new();
            }
            let x = crate::audio::bounce(tracks, tempo, map, sf.as_deref(), from, to);
            let l: Vec<f32> = x.iter().step_by(2).copied().collect();
            let r: Vec<f32> = x.iter().skip(1).step_by(2).copied().collect();
            let res = lg_fx::mastering::analyze(&l, &r, crate::audio::rate() as f32);
            app.tell(format!("Mastering Assistant analyzed {:.1} s: {:.1} LUFS-I", l.len() as f32 / crate::audio::rate() as f32, res.lufs));
            lg_fx::mastering::MasteringAssistant::analysis_floats(&res)
        }
        Action::LoadIr(init) => {
            let Some(src) = kn_ui::files::FileDialog::new().set_title("Load an impulse response").add_filter("Impulse Response", &["wav", "WAV", "aif", "aiff", "AIF", "AIFF", "aifc", "amb"]).pick_file() else { return Vec::new() };
            let Some(dir) = lg_fx::space_convolver::ir_folders().into_iter().next() else { return Vec::new() };
            let _ = std::fs::create_dir_all(&dir);
            // (a discrete set: every speaker's file comes along, listed by its _L file)
            let set: Vec<std::path::PathBuf> = lg_fx::ir_files::discrete_set(&src).map(|v| v.into_iter().map(|(_, p)| p).collect()).unwrap_or_else(|| vec![src.clone()]);
            let src = set.iter().find(|p| lg_fx::ir_files::discrete_part(p).is_some_and(|(_, c)| c == lg_dsp::surround::Ch::L)).cloned().unwrap_or(src);
            for f in &set {
                let d = dir.join(f.file_name().unwrap_or_default());
                if d != *f && std::fs::copy(f, &d).is_err() {
                    app.tell("Couldn't copy the impulse response");
                    return Vec::new();
                }
            }
            let dest = dir.join(src.file_name().unwrap_or_default());
            let list = lg_fx::space_convolver::user_irs();
            match list.iter().position(|p| p.file_name() == dest.file_name()) {
                Some(i) => {
                    let mut v = vec![(lg_fx::space_convolver::IR_MODE, 1.0), (lg_fx::space_convolver::SAMPLED_IR, (i + 1) as f32)];
                    if init {
                        v.extend(lg_fx::space_convolver::init_envelopes());
                    }
                    v
                }
                None => Vec::new(),
            }
        }
        Action::LearnFromFile(reference) => {
            let Some(path) = kn_ui::files::FileDialog::new().set_title("Generate a spectrum from an audio file").add_filter("Audio", &["wav", "aif", "aiff", "flac", "mp3", "ogg"]).pick_file() else { return Vec::new() };
            let Some(x) = crate::audio::load_audio(&path) else {
                app.tell("Couldn't read that audio file");
                return Vec::new();
            };
            let l: Vec<f32> = x.iter().step_by(2).copied().collect();
            let r: Vec<f32> = x.iter().skip(1).step_by(2).copied().collect();
            let mut m = lg_fx::match_eq::MatchEq::new(crate::audio::rate() as f32);
            m.learn_from(reference, &l, &r);
            let base = if reference { lg_fx::match_eq::REFERENCE } else { lg_fx::match_eq::CURRENT };
            let mut out: Vec<(u32, f32)> = m.spectrum(reference).into_iter().enumerate().map(|(k, v)| (base + k as u32, v)).collect();
            out.push((if reference { lg_fx::match_eq::HAS_REFERENCE } else { lg_fx::match_eq::HAS_CURRENT }, 1.0));
            out
        }
        Action::SavePattern(n) => {
            use lg_fx::beat_breaker::*;
            let Some((_, params, values)) = crate::pluginwin::effect_state_pub(app, slot.0, slot.1) else { return Vec::new() };
            let pat = (v(&params, &values, EDITING).round() as usize).clamp(1, 10) - 1;
            let mut body = format!("len {}\ncount {}\n", v(&params, &values, pat_len(pat)), v(&params, &values, pat_count(pat)));
            for s in 0..MAX_SLICES {
                for f in 0..NF {
                    body += &format!("{s} {f} {}\n", v(&params, &values, slice_id(pat, s, f)));
                }
            }
            if let Some(d) = patterns_dir() {
                let _ = std::fs::create_dir_all(&d);
                if std::fs::write(d.join(format!("{}.txt", n.replace('/', "-"))), body).is_ok() {
                    app.tell(format!("Saved the pattern “{n}”"));
                }
            }
            let _ = name;
            Vec::new()
        }
        Action::LoadPattern(path) => {
            use lg_fx::beat_breaker::*;
            let Some((_, params, values)) = crate::pluginwin::effect_state_pub(app, slot.0, slot.1) else { return Vec::new() };
            let pat = (v(&params, &values, EDITING).round() as usize).clamp(1, 10) - 1;
            let Ok(t) = std::fs::read_to_string(&path) else { return Vec::new() };
            let mut out = Vec::new();
            for l in t.lines() {
                let w: Vec<&str> = l.split_whitespace().collect();
                match w.as_slice() {
                    ["len", x] => out.push((pat_len(pat), x.parse().unwrap_or(3.0))),
                    ["count", x] => out.push((pat_count(pat), x.parse().unwrap_or(8.0))),
                    [s, f, x] => {
                        if let (Ok(s), Ok(f), Ok(x)) = (s.parse::<usize>(), f.parse::<usize>(), x.parse::<f32>()) {
                            out.push((slice_id(pat, s.min(MAX_SLICES - 1), f.min(NF - 1)), x));
                        }
                    }
                    _ => {}
                }
            }
            out
        }
    }
}

#[cfg(test)]
mod tube_tests {
    #[test]
    fn the_tube_eq_units_cover_every_parameter() {
        let fx = lg_fx::by_logic_name("Vintage Tube EQ", 48000.0).expect("Vintage Tube EQ");
        let mut ids: Vec<u32> = super::TUBE_UNITS.iter().flat_map(|u| u.1.iter().copied()).collect();
        ids.sort_unstable();
        let mut all: Vec<u32> = fx.params().iter().map(|p| p.id).collect();
        all.sort_unstable();
        assert_eq!(ids, all);
    }
}
