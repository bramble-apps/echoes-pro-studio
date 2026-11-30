//! The displays of the smaller effects, after the guide (no pictures of these windows are in the
//! research: each follows the guide's words and the style of Studio's other effect windows). The
//! display sits above the plug-in's controls:
//!
//! - Bitcrusher, Distortion, Overdrive, Phase Distortion, Clip Distortion: a sine run through
//!   the effect with the window's settings, over the dry sine (Bitcrusher: the green dot at the
//!   upper left is Clip Level).
//! - Tremolo: two cycles of the gain for left and right; the height is Depth; the green handle
//!   at a cycle's left is Offset, the one at its right Symmetry, the blue ones Phase.
//! - Ensemble: LFO 1 (green handle), LFO 2 (blue) and the random LFO (white) in three thirds;
//!   up / down is intensity, left / right is rate.
//! - Enveloper: the attack and release curves between the Attack Gain and Release Gain sliders.
//! - Exciter: the frequency display with the green cutoff line. SubBass: the upper and lower
//!   bands. Spectral Gate: the band of Center Frequency and Bandwidth. Stereo Spread: the bands
//!   and intensities (left channel above, right below). Phaser: the green sweep range between
//!   Floor and Ceiling (drag it to move both). Ringshifter: the LFO's waveform.
//! - EnVerb and AutoFilter: the envelope with its handles and the fields under it.
//! - Multipressor: the bands with their gain change (blue bars), make-up bars and crossover
//!   edges, each band's level meter with the two threshold arrows, the output meter.
//! - Adaptive Limiter: Input, Reduction and Output meters with their Margin fields, and Optimal
//!   Lookahead with Apply. Expander and Silver Compressor: their meters.
//! - Legacy: DeEsser (Detector left, Suppressor right, the two displays, Smoothing and the
//!   Activity LED between them), Denoiser, Fat EQ (each band's curve), GoldVerb / PlatinumVerb
//!   (the room), Silver Gate (sliders and knobs). Single Band EQ shows the chosen mode's controls.

use std::hash::{Hash, Hasher};

use egui::{Align2, Color32, Pos2, Rect, Sense, Stroke, pos2, vec2};
use lg_dsp::{Param, Unit};

use crate::fxviews::Live;
use crate::look;

type Set = Vec<(u32, f32)>;

pub const NAMES: &[&str] = &[
    "Bitcrusher", "Distortion", "Overdrive", "Phase Distortion", "Clip Distortion", "Tremolo", "Ensemble", "Enveloper", "Exciter", "SubBass", "Spectral Gate", "Stereo Spread", "Phaser", "Ringshifter",
    "EnVerb", "AutoFilter", "Multipressor", "Adaptive Limiter", "Expander", "Silver Compressor", "DeEsser", "Denoiser", "Fat EQ", "GoldVerb", "PlatinumVerb", "Silver Gate", "Single Band EQ",
];

pub fn has(name: &str) -> bool {
    NAMES.contains(&name)
}

pub fn default_size(name: &str) -> Option<egui::Vec2> {
    Some(match name {
        "Multipressor" => vec2(820.0, 760.0),
        "AutoFilter" => vec2(620.0, 760.0),
        "Phaser" | "Ringshifter" | "PlatinumVerb" | "GoldVerb" | "EnVerb" | "Fat EQ" => vec2(560.0, 700.0),
        "Adaptive Limiter" | "Clip Distortion" | "Ensemble" => vec2(560.0, 560.0),
        "DeEsser" => vec2(760.0, 360.0),
        n if has(n) => vec2(540.0, 480.0),
        _ => return None,
    })
}

const GREEN: Color32 = Color32::from_rgb(0x4c, 0xd9, 0x64);
const BLUE: Color32 = Color32::from_rgb(0x3a, 0x9c, 0xf6);
const BANDS: [Color32; 5] = [Color32::from_rgb(0xe0, 0x4a, 0x3f), Color32::from_rgb(0xec, 0x8f, 0x2e), Color32::from_rgb(0x5b, 0xc2, 0x4a), Color32::from_rgb(0x3a, 0x9c, 0xf6), Color32::from_rgb(0xa0, 0x6a, 0xe0)];

/// The window's parameters by name.
struct P<'a> {
    name: &'a str,
    params: &'a [Param],
    values: &'a [f32],
}

impl P<'_> {
    fn prm(&self, n: &str) -> Option<(&Param, f32)> {
        self.params.iter().position(|p| p.name == n).map(|i| (&self.params[i], self.values[i]))
    }
    fn get(&self, n: &str) -> f32 {
        self.prm(n).map_or(0.0, |x| x.1)
    }
    fn on(&self, n: &str) -> bool {
        self.get(n) >= 0.5
    }
    fn put(&self, set: &mut Set, n: &str, v: f32) {
        if let Some((p, _)) = self.prm(n) {
            set.push((p.id, v.clamp(p.min, p.max)));
        }
    }
    /// Adds `d` (a share of the range, or of its log range for Hz) to a parameter.
    fn nudge(&self, set: &mut Set, n: &str, d: f32) {
        if let Some((p, v)) = self.prm(n) {
            let nv = if p.unit == Unit::Hz && p.min > 0.0 { v * (p.max / p.min).powf(d) } else { v + d * (p.max - p.min) };
            set.push((p.id, nv.clamp(p.min, p.max)));
        }
    }
    fn hash(&self, extra: &str) -> u64 {
        let mut h = std::collections::hash_map::DefaultHasher::new();
        self.name.hash(&mut h);
        extra.hash(&mut h);
        for v in self.values {
            v.to_bits().hash(&mut h);
        }
        h.finish()
    }
}

fn text_of(p: &Param, v: f32) -> String {
    match p.unit {
        Unit::Hz if v >= 1000.0 => format!("{:.2} kHz", v / 1000.0),
        Unit::Hz => format!("{v:.0} Hz"),
        Unit::Ms if v >= 1000.0 => format!("{:.2} s", v / 1000.0),
        Unit::Ms => format!("{v:.0} ms"),
        Unit::Percent => format!("{v:.0} %"),
        Unit::Db => format!("{v:+.1} dB"),
        _ => format!("{v:.2}"),
    }
}

fn rows(ui: &mut egui::Ui, pp: &P, set: &mut Set, names: &[&str], salt: &str) {
    let mut p = Vec::new();
    let mut v = Vec::new();
    for n in names {
        if let Some((prm, val)) = pp.prm(n) {
            p.push(prm.clone());
            v.push(val);
        }
    }
    set.extend(crate::pluginwin::control_rows(ui, &p, &v, &[], salt));
}

/// Every shown parameter that isn't in `used` (or behind the footer's disclosure arrow).
fn rest(ui: &mut egui::Ui, pp: &P, set: &mut Set, used: &[&str]) {
    let ext = crate::pluginwin::extended(pp.name);
    let names: Vec<&str> = pp.params.iter().filter(|p| !p.hidden && !used.contains(&p.name) && !ext.contains(&p.name)).map(|p| p.name).collect();
    rows(ui, pp, set, &names, "fxdisp");
}

fn panel(ui: &mut egui::Ui, h: f32) -> (Rect, egui::Painter) {
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), h), Sense::hover());
    let p = ui.painter().with_clip_rect(r);
    p.rect_filled(r, 6.0, look::lcd_bg());
    ui.add_space(6.0);
    (r, p)
}

fn handle(ui: &mut egui::Ui, key: &str, at: Pos2, col: Color32) -> egui::Response {
    let resp = ui.interact(Rect::from_center_size(at, vec2(18.0, 18.0)), ui.scope_id().with(("fxdisp-handle", key)), Sense::click_and_drag());
    let rad = if resp.hovered() || resp.dragged() { 6.5 } else { 5.0 };
    ui.painter().circle_filled(at, rad, col);
    ui.painter().circle_stroke(at, rad, Stroke::new(1.0, Color32::from_black_alpha(140)));
    resp
}

fn line(p: &egui::Painter, pts: Vec<Pos2>, col: Color32, w: f32) {
    if pts.len() > 1 {
        p.add(egui::Shape::line(pts, Stroke::new(w, col)));
    }
}

/// x of a frequency on a logarithmic axis from `lo` to `hi`.
fn fx(r: Rect, f: f32, lo: f32, hi: f32) -> f32 {
    r.min.x + r.width() * ((f.max(lo * 0.5) / lo).ln() / (hi / lo).ln()).clamp(0.0, 1.0)
}

fn freq_axis(p: &egui::Painter, r: Rect, lo: f32, hi: f32) {
    for (f, t) in [(50.0, "50"), (100.0, "100"), (200.0, "200"), (500.0, "500"), (1000.0, "1k"), (2000.0, "2k"), (5000.0, "5k"), (10000.0, "10k")] {
        if f > lo && f < hi {
            let x = fx(r, f, lo, hi);
            p.line_segment([pos2(x, r.min.y), pos2(x, r.max.y)], Stroke::new(1.0, Color32::from_white_alpha(14)));
            p.text(pos2(x, r.max.y - 2.0), Align2::CENTER_BOTTOM, t, look::regular(9.0), look::text_dim());
        }
    }
}

/// The effect run on `input` with the window's settings (and `over` on top), kept until a
/// setting changes.
fn probe(ui: &egui::Ui, pp: &P, input: &[f32], over: &[(u32, f32)], key: &str) -> Vec<f32> {
    let h = pp.hash(key);
    let id = egui::Id::unique(("fxdisp-probe", pp.name, key));
    if let Some((hh, v)) = ui.data(|d| d.get_temp::<(u64, Vec<f32>)>(id)) {
        if hh == h {
            return v;
        }
    }
    let mut out = input.to_vec();
    if let Some(mut fx) = lg_fx::by_logic_name(pp.name, 48000.0) {
        for (p, v) in pp.params.iter().zip(pp.values) {
            fx.set(p.id, *v);
        }
        for (id, v) in over {
            fx.set(*id, *v);
        }
        let mut r = input.to_vec();
        fx.process(&mut out, &mut r);
    }
    ui.data_mut(|d| d.insert_temp(id, (h, out.clone())));
    out
}

const CURVE_N: usize = 96;

/// The effect's frequency response in dB at CURVE_N points from 20 Hz to 20 kHz.
fn response(ui: &egui::Ui, pp: &P, over: &[(u32, f32)], key: &str) -> Vec<f32> {
    let h = pp.hash(key);
    let id = egui::Id::unique(("fxdisp-resp", pp.name, key));
    if let Some((hh, v)) = ui.data(|d| d.get_temp::<(u64, Vec<f32>)>(id)) {
        if hh == h {
            return v;
        }
    }
    let mut imp = vec![0.0f32; 4096];
    imp[0] = 1.0;
    let ir = probe(ui, pp, &imp, over, &format!("{key}-ir"));
    let out: Vec<f32> = (0..CURVE_N)
        .map(|k| {
            let f = 20.0 * 1000f32.powf(k as f32 / (CURVE_N - 1) as f32);
            let w = std::f32::consts::TAU * f / 48000.0;
            let (mut re, mut im) = (0.0f32, 0.0f32);
            for (n, x) in ir.iter().enumerate() {
                re += x * (w * n as f32).cos();
                im -= x * (w * n as f32).sin();
            }
            20.0 * (re * re + im * im).sqrt().max(1e-6).log10()
        })
        .collect();
    ui.data_mut(|d| d.insert_temp(id, (h, out.clone())));
    out
}

/// A row of value fields (drag up and down, double-click to type), each under its name.
fn fields(ui: &mut egui::Ui, pp: &P, set: &mut Set, names: &[&str]) {
    let w = ((ui.available_width() - 8.0 * (names.len() as f32 - 1.0)) / names.len() as f32).min(96.0);
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 36.0), Sense::hover());
    for (k, n) in names.iter().enumerate() {
        let Some((prm, mut v)) = pp.prm(n) else { continue };
        let c = Rect::from_min_size(pos2(r.min.x + k as f32 * (w + 8.0), r.min.y), vec2(w, 36.0));
        ui.painter().text(pos2(c.center().x, c.min.y), Align2::CENTER_TOP, prm.name, look::regular(10.0), look::text_dim());
        let slot = Rect::from_min_max(pos2(c.min.x, c.min.y + 15.0), c.max);
        ui.painter().rect_filled(slot, 3.0, look::lcd_bg());
        let prm2 = prm.clone();
        if crate::widgets::value_slot(ui, slot, ui.scope_id().with(("fxdisp-field", prm.id)), &mut v, prm.min, prm.max, prm.default, (prm.max - prm.min) / 200.0, &|x| text_of(&prm2, x)) {
            set.push((prm.id, v));
        }
    }
    ui.add_space(6.0);
}

/// A vertical level bar from `lo` to `hi` dB.
fn vbar(p: &egui::Painter, r: Rect, db: f32, lo: f32, hi: f32, col: Color32) {
    p.rect_filled(r, 2.0, look::group_bg());
    let f = ((db - lo) / (hi - lo)).clamp(0.0, 1.0);
    p.rect_filled(Rect::from_min_max(pos2(r.min.x, r.max.y - r.height() * f), r.max), 2.0, col);
}

fn level_col(db: f32) -> Color32 {
    if db > -0.1 { look::record_red() } else if db > -6.0 { Color32::from_rgb(0xe8, 0xc0, 0x30) } else { GREEN }
}

pub fn view(ui: &mut egui::Ui, name: &str, params: &[Param], values: &[f32], live: &Live, slot: (usize, usize), set: &mut Set) {
    let pp = P { name, params, values };
    ui.add_space(4.0);
    match name {
        "Bitcrusher" | "Distortion" | "Overdrive" | "Phase Distortion" | "Clip Distortion" => {
            wave(ui, &pp, set);
            rest(ui, &pp, set, &[]);
        }
        "Tremolo" => {
            tremolo(ui, &pp, set);
            rest(ui, &pp, set, &[]);
        }
        "Ensemble" => {
            ensemble(ui, &pp, set);
            rest(ui, &pp, set, &[]);
        }
        "Enveloper" => {
            enveloper(ui, &pp, set);
            rest(ui, &pp, set, &["Attack Gain", "Release Gain"]);
        }
        "Exciter" | "SubBass" | "Spectral Gate" | "Stereo Spread" | "Phaser" => {
            spectrum(ui, &pp, set);
            rest(ui, &pp, set, &[]);
        }
        "Ringshifter" => {
            let (r, p) = panel(ui, 70.0);
            let (sym, sm) = (pp.get("LFO Symmetry") / 100.0, pp.get("LFO Smooth") / 100.0);
            let col = if pp.on("LFO") { GREEN } else { look::text_dim() };
            p.text(r.left_top() + vec2(8.0, 6.0), Align2::LEFT_TOP, "LFO", look::regular(10.0), look::text_dim());
            p.line_segment([pos2(r.min.x, r.center().y), pos2(r.max.x, r.center().y)], Stroke::new(1.0, Color32::from_white_alpha(20)));
            let pts = (0..=200)
                .map(|i| {
                    let q = (i as f32 / 100.0).fract();
                    let t = if q < sym.max(0.01) { 2.0 * q / sym.max(0.01) - 1.0 } else { 1.0 - 2.0 * (q - sym) / (1.0 - sym).max(0.01) };
                    let y = t * (1.0 - sm) + (0.5 * std::f32::consts::PI * t).sin() * sm;
                    pos2(r.min.x + 40.0 + (r.width() - 50.0) * i as f32 / 200.0, r.center().y - y * (r.height() * 0.5 - 10.0))
                })
                .collect();
            line(&p, pts, col, 1.5);
            rest(ui, &pp, set, &[]);
        }
        "EVOC 20 TrackOscillator" => {
            // the Root/Scale keyboard: the scale's notes lit green; a click adds / removes a note
            // and makes the result the user scale
            use lg_fx::evoc::{scale_notes, USER_NOTES, USER_SCALE};
            let id_val = |id: u32| params.iter().position(|q| q.id == id).map_or(0.0, |i| values[i]);
            let user: [bool; 12] = std::array::from_fn(|k| id_val(USER_NOTES + k as u32) >= 0.5);
            let (root, scale) = (pp.get("Root").round() as usize % 12, pp.get("Scale").round() as usize);
            let lit = scale_notes(root, scale, &user);
            ui.label(egui::RichText::new("Root / Scale: click keys to add (green) or remove notes").color(look::text_dim()).size(10.0));
            if let Some(pc) = crate::scalekb::keyboard(ui, "evoc-kb", &lit, (scale != 0 && scale != USER_SCALE).then_some(root), 60.0) {
                let new = lg_fx::pitchfx::click_note(&lit, pc);
                for (k, on) in new.iter().enumerate() {
                    set.push((USER_NOTES + k as u32, *on as u8 as f32));
                }
                pp.put(set, "Scale", USER_SCALE as f32);
            }
            rest(ui, &pp, set, &[]);
        }
        "EnVerb" => {
            envelope(ui, &pp, set, Some("Predelay"), Some("Hold"));
            fields(ui, &pp, set, &["Predelay", "Attack", "Decay", "Sustain", "Hold", "Release"]);
            rest(ui, &pp, set, &["Predelay", "Attack", "Decay", "Sustain", "Hold", "Release"]);
        }
        "AutoFilter" => autofilter(ui, &pp, live, set),
        "Multipressor" => multipressor(ui, &pp, live, set),
        "Adaptive Limiter" => adaptive(ui, &pp, live, slot, set),
        "Expander" => {
            let (r, p) = panel(ui, 76.0);
            for (k, (n, lo, hi)) in [("Input", -60.0, 6.0), ("Expansion", 0.0, 24.0), ("Output", -60.0, 6.0)].into_iter().enumerate() {
                let db = live.get(n).unwrap_or(if k == 1 { 0.0 } else { -120.0 });
                let bar = Rect::from_min_size(pos2(r.min.x + 90.0, r.min.y + 10.0 + k as f32 * 22.0), vec2(r.width() - 170.0, 12.0));
                p.text(pos2(bar.min.x - 8.0, bar.center().y), Align2::RIGHT_CENTER, n, look::regular(11.0), look::text_dim());
                p.rect_filled(bar, 2.0, look::group_bg());
                let f = ((db - lo) / (hi - lo)).clamp(0.0, 1.0);
                p.rect_filled(Rect::from_min_size(bar.min, vec2(bar.width() * f, bar.height())), 2.0, if k == 1 { BLUE } else { level_col(db) });
                p.text(pos2(bar.max.x + 8.0, bar.center().y), Align2::LEFT_CENTER, if db <= -119.0 { "−∞".into() } else { format!("{db:.1} dB") }, look::regular(11.0), look::text());
            }
            rest(ui, &pp, set, &[]);
        }
        "Silver Compressor" => {
            let (r, p) = panel(ui, 34.0);
            let gr = live.get("Gain Reduction").unwrap_or(0.0).abs();
            let bar = Rect::from_min_size(pos2(r.min.x + 120.0, r.min.y + 11.0), vec2(r.width() - 200.0, 12.0));
            p.text(pos2(bar.min.x - 8.0, bar.center().y), Align2::RIGHT_CENTER, "Gain Reduction", look::regular(11.0), look::text_dim());
            p.rect_filled(bar, 2.0, look::group_bg());
            // (the meter grows from the right, as reduction meters do)
            let w = bar.width() * (gr / 30.0).clamp(0.0, 1.0);
            p.rect_filled(Rect::from_min_max(pos2(bar.max.x - w, bar.min.y), bar.max), 2.0, Color32::from_rgb(0xe8, 0xc0, 0x30));
            p.text(pos2(bar.max.x + 8.0, bar.center().y), Align2::LEFT_CENTER, format!("−{gr:.1} dB"), look::regular(11.0), look::text());
            rest(ui, &pp, set, &[]);
        }
        "DeEsser" => deesser(ui, &pp, live, set),
        "Denoiser" => {
            let (r, p) = panel(ui, 150.0);
            let (thr, red, tr) = (pp.get("Threshold"), pp.get("Reduce"), pp.get("Transition") * 3.0 + 0.5);
            let at = |x: f32, y: f32| pos2(r.min.x + r.width() * (x + 100.0) / 100.0, r.max.y - r.height() * ((y + 100.0) / 100.0).clamp(0.0, 1.0));
            line(&p, vec![at(-100.0, -100.0), at(0.0, 0.0)], Color32::from_white_alpha(40), 1.0);
            let tx = at(thr, 0.0).x;
            p.line_segment([pos2(tx, r.min.y), pos2(tx, r.max.y)], Stroke::new(1.0, Color32::from_white_alpha(40)));
            p.text(pos2(tx + 4.0, r.min.y + 4.0), Align2::LEFT_TOP, "Threshold", look::regular(9.0), look::text_dim());
            // under the threshold the level drops by Reduce; Transition softens the step
            let pts = (0..=100).map(|i| {
                let x = -100.0 + i as f32;
                let s = ((thr - x) / tr).clamp(0.0, 1.0);
                at(x, x + red * s * s * (3.0 - 2.0 * s))
            });
            line(&p, pts.collect(), GREEN, 1.8);
            rest(ui, &pp, set, &[]);
        }
        "Fat EQ" => {
            let (r, p) = panel(ui, 170.0);
            freq_axis(&p, r, 20.0, 20000.0);
            p.line_segment([pos2(r.min.x, r.center().y), pos2(r.max.x, r.center().y)], Stroke::new(1.0, Color32::from_white_alpha(30)));
            let to_pts = |ys: &[f32]| -> Vec<Pos2> { ys.iter().enumerate().map(|(i, y)| pos2(r.min.x + r.width() * i as f32 / (CURVE_N - 1) as f32, r.center().y - (y / 24.0).clamp(-1.0, 1.0) * r.height() * 0.5)).collect() };
            let ons: Vec<(u32, bool)> = params.iter().zip(values).filter(|(q, _)| q.name.starts_with("Band ") && q.name.ends_with(" On")).map(|(q, v)| (q.id, *v >= 0.5)).collect();
            let master = pp.prm("Master Gain").map(|x| x.0.id);
            for (b, (_, on)) in ons.iter().enumerate() {
                if !on {
                    continue;
                }
                let mut over: Vec<(u32, f32)> = ons.iter().enumerate().filter(|(o, _)| *o != b).map(|(_, (id, _))| (*id, 0.0)).collect();
                over.extend(master.map(|m| (m, 0.0)));
                let ys = response(ui, &pp, &over, &format!("band{b}"));
                line(&p, to_pts(&ys), BANDS[b % 5], 1.0);
            }
            let total = response(ui, &pp, &[], "all");
            line(&p, to_pts(&total), look::text(), 2.0);
            p.text(r.left_top() + vec2(6.0, 4.0), Align2::LEFT_TOP, "+24 dB", look::regular(9.0), look::text_dim());
            p.text(r.left_bottom() + vec2(6.0, -14.0), Align2::LEFT_BOTTOM, "−24 dB", look::regular(9.0), look::text_dim());
            rest(ui, &pp, set, &[]);
        }
        "GoldVerb" | "PlatinumVerb" => {
            let (r, p) = panel(ui, 150.0);
            let (shape, size) = (pp.get("Room Shape").round().clamp(3.0, 7.0) as usize, pp.get("Room Size"));
            let rad = (r.height() * 0.5 - 10.0) * (0.25 + 0.75 * (size - 2.0) / 28.0);
            let c = r.center();
            let pts: Vec<Pos2> = (0..shape)
                .map(|k| {
                    let a = std::f32::consts::TAU * k as f32 / shape as f32 - std::f32::consts::FRAC_PI_2;
                    c + vec2(a.cos(), a.sin()) * rad
                })
                .collect();
            p.add(egui::Shape::convex_polygon(pts, Color32::from_rgba_unmultiplied(0xe8, 0xc0, 0x30, 40), Stroke::new(1.5, Color32::from_rgb(0xe8, 0xc0, 0x30))));
            // the two speakers, Stereo Base apart
            let half = rad * 0.6 * pp.get("Stereo Base") / 10.0;
            for s in [-1.0, 1.0] {
                p.circle_filled(c + vec2(s * half, rad * 0.25), 3.0, look::text());
            }
            p.text(r.left_top() + vec2(8.0, 6.0), Align2::LEFT_TOP, format!("Room Shape {shape}   Room Size {size:.0} m"), look::regular(10.0), look::text_dim());
            // knobs for High Cut, Density and Reverb Time; sliders for the rest
            let kn = ["High Cut", "Density", "Reverb Time"];
            knobs(ui, &pp, set, &kn);
            rest(ui, &pp, set, &kn);
        }
        "Silver Gate" => {
            rows(ui, &pp, set, &["Lookahead", "Threshold"], "fxdisp");
            ui.add_space(8.0);
            knobs(ui, &pp, set, &["Attack", "Hold", "Release"]);
        }
        "Single Band EQ" => {
            // the mode buttons; the controls under them are the ones the chosen type uses
            let Some((mode, mv)) = pp.prm("Mode") else { return };
            let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 26.0), Sense::hover());
            let w = (r.width() - 4.0 * 4.0) / 5.0;
            let cur = mv.round() as usize;
            for (k, n) in mode.choices.iter().enumerate() {
                let b = Rect::from_min_size(pos2(r.min.x + k as f32 * (w + 4.0), r.min.y), vec2(w, 24.0));
                let resp = ui.interact(b, ui.scope_id().with(("fxdisp-sbmode", k)), Sense::click());
                ui.painter().rect_filled(b, 5.0, if cur == k { look::accent() } else if resp.hovered() { look::button_on() } else { look::group_bg() });
                ui.painter().text(b.center(), Align2::CENTER_CENTER, *n, look::regular(12.0), if cur == k { Color32::WHITE } else { look::text() });
                if resp.clicked() {
                    set.push((mode.id, k as f32));
                }
            }
            ui.add_space(6.0);
            let shown: &[&str] = match cur {
                0 | 4 => &["Frequency", "Slope"],
                2 => &["Frequency", "Gain", "Q Factor"],
                _ => &["Frequency", "Gain"],
            };
            rows(ui, &pp, set, shown, "fxdisp");
        }
        _ => rest(ui, &pp, set, &[]),
    }
}

/// A row of knobs.
fn knobs(ui: &mut egui::Ui, pp: &P, set: &mut Set, names: &[&str]) {
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 84.0), Sense::hover());
    let w = r.width() / names.len() as f32;
    for (k, n) in names.iter().enumerate() {
        let Some((prm, mut v)) = pp.prm(n) else { continue };
        let kr = Rect::from_center_size(pos2(r.min.x + w * (k as f32 + 0.5), r.center().y), vec2(60.0, 76.0));
        let prm2 = prm.clone();
        if crate::widgets::knob(ui, kr, ui.scope_id().with(("fxdisp-knob", prm.id)), &mut v, prm.min, prm.max, prm.default, prm.name, &|x| text_of(&prm2, x)) {
            set.push((prm.id, v));
        }
    }
    ui.add_space(6.0);
}

/// A sine through the effect, over the dry sine.
fn wave(ui: &mut egui::Ui, pp: &P, set: &mut Set) {
    let (r, p) = panel(ui, 150.0);
    const CYCLE: usize = 240;
    let input: Vec<f32> = (0..CYCLE * 8).map(|i| 0.5 * (std::f32::consts::TAU * i as f32 / CYCLE as f32).sin()).collect();
    let out = probe(ui, pp, &input, &[], "wave");
    let n = CYCLE * 2;
    let from = input.len() - n;
    let half = r.height() * 0.5 - 8.0;
    let pts = |x: &[f32]| -> Vec<Pos2> { x[from..].iter().enumerate().map(|(i, y)| pos2(r.min.x + r.width() * i as f32 / (n - 1) as f32, r.center().y - y.clamp(-1.0, 1.0) * half)).collect() };
    p.line_segment([pos2(r.min.x, r.center().y), pos2(r.max.x, r.center().y)], Stroke::new(1.0, Color32::from_white_alpha(20)));
    line(&p, pts(&input), Color32::from_white_alpha(60), 1.0);
    line(&p, pts(&out), look::accent(), 1.6);
    if pp.name == "Bitcrusher" {
        // Clip Level: the green dot at the upper left, and its two lines
        let g = 10f32.powf(pp.get("Clip Level") / 20.0);
        let y = r.center().y - g * half;
        for yy in [y, r.center().y + g * half] {
            p.line_segment([pos2(r.min.x, yy), pos2(r.max.x, yy)], Stroke::new(1.0, Color32::from_rgba_unmultiplied(0x4c, 0xd9, 0x64, 90)));
        }
        let resp = handle(ui, "clip", pos2(r.min.x + 12.0, y), GREEN);
        if resp.dragged() {
            let ng = ((r.center().y - (y + resp.drag_delta().y)) / half).clamp(0.0032, 1.0);
            pp.put(set, "Clip Level", 20.0 * ng.log10());
        }
    }
}

fn tremolo(ui: &mut egui::Ui, pp: &P, set: &mut Set) {
    let (r, p) = panel(ui, 150.0);
    let depth = pp.get("Depth") / 100.0;
    let sym = (pp.get("Symmetry") / 100.0).clamp(0.01, 0.99);
    let sm = pp.get("Smoothing") / 100.0;
    let st = pp.get("Stereophase") / 360.0;
    let off = pp.get("Offset") / 100.0;
    // the engine's wave: a pulse of Symmetry's width, rounded by Smoothing (per-cycle time)
    const N: usize = 300;
    let a = 1.0 - (-std::f32::consts::TAU * (2.0 + 400.0 * (1.0 - sm).powi(2)) / N as f32).exp();
    let run = |shift: f32| -> Vec<f32> {
        let mut y = 1.0f32;
        (0..N * 4)
            .map(|i| {
                let q = (i as f32 / N as f32 + shift).rem_euclid(1.0);
                y += a * (if q < sym { 1.0 } else { 0.0 } - y);
                (1.0 - depth * (1.0 - y) + off * depth * 0.5).clamp(0.0, 1.0)
            })
            .skip(N * 2)
            .collect()
    };
    let inner = r.shrink2(vec2(16.0, 14.0));
    let cw = inner.width() / 2.0;
    let at = |i: usize, g: f32| pos2(inner.min.x + inner.width() * i as f32 / (N * 2 - 1) as f32, inner.max.y - inner.height() * g);
    p.line_segment([pos2(inner.min.x + cw, r.min.y), pos2(inner.min.x + cw, r.max.y)], Stroke::new(1.0, Color32::from_white_alpha(20)));
    let (l, rt) = (run(0.0), run(st));
    line(&p, rt.iter().enumerate().map(|(i, g)| at(i, *g)).collect(), BLUE, 1.4);
    line(&p, l.iter().enumerate().map(|(i, g)| at(i, *g)).collect(), GREEN, 1.6);
    // the handles: green at the cycle's left (Offset) and right (Symmetry), blue for Phase
    let top = inner.min.y + inner.height() * (1.0 - (1.0 + off * depth * 0.5).clamp(0.0, 1.0));
    let h = handle(ui, "trem-offset", pos2(inner.min.x, top), GREEN);
    if h.dragged() {
        pp.nudge(set, "Offset", (h.drag_delta().x - h.drag_delta().y) / cw);
    }
    let h = handle(ui, "trem-sym", pos2(inner.min.x + cw * sym, top), GREEN);
    if h.dragged() {
        pp.nudge(set, "Symmetry", h.drag_delta().x / cw);
    }
    let shift = (-st).rem_euclid(1.0);
    for c in 0..2 {
        let h = handle(ui, if c == 0 { "trem-ph0" } else { "trem-ph1" }, pos2(inner.min.x + cw * (c as f32 + shift).min(1.999), inner.max.y), BLUE);
        if h.dragged() {
            pp.nudge(set, "Stereophase", -h.drag_delta().x / cw);
        }
    }
}

fn ensemble(ui: &mut egui::Ui, pp: &P, set: &mut Set) {
    let (r, p) = panel(ui, 150.0);
    let w = r.width() / 3.0;
    for (k, (title, rate, int, on, col)) in [("LFO 1", "LFO 1 Rate", "LFO 1 Intensity", "LFO 1", GREEN), ("LFO 2", "LFO 2 Rate", "LFO 2 Intensity", "LFO 2", BLUE), ("Random", "Random Rate", "Random Intensity", "Random", Color32::WHITE)].into_iter().enumerate() {
        let c = Rect::from_min_size(pos2(r.min.x + w * k as f32, r.min.y), vec2(w, r.height())).shrink(10.0);
        if k > 0 {
            p.line_segment([pos2(c.min.x - 10.0, r.min.y), pos2(c.min.x - 10.0, r.max.y)], Stroke::new(1.0, Color32::from_white_alpha(24)));
        }
        p.text(c.left_top(), Align2::LEFT_TOP, title, look::regular(10.0), look::text_dim());
        let Some((rp, rv)) = pp.prm(rate) else { continue };
        let fr = ((rv / rp.min).ln() / (rp.max / rp.min).ln()).clamp(0.0, 1.0);
        let fi = pp.get(int) / 100.0;
        let live = pp.on(on);
        // the LFO as a wave: more cycles for a higher rate, taller for more intensity
        let cycles = 1.0 + 7.0 * fr;
        let pts: Vec<Pos2> = (0..=120)
            .map(|i| {
                let t = i as f32 / 120.0;
                let y = if k == 2 {
                    // (sample and hold: a fixed pseudo-random step per cycle)
                    let s = (t * cycles * 2.0).floor();
                    ((s * 12.9898).sin() * 43758.547).fract()
                } else {
                    (std::f32::consts::TAU * t * cycles).sin()
                };
                pos2(c.min.x + c.width() * t, c.center().y + 6.0 - y * fi * (c.height() * 0.5 - 12.0))
            })
            .collect();
        line(&p, pts, if live { col.gamma_multiply(0.55) } else { Color32::from_white_alpha(30) }, 1.2);
        let at = pos2(c.min.x + c.width() * fr, c.max.y - (c.height() - 14.0) * fi);
        let h = handle(ui, title, at, col);
        if h.dragged() {
            pp.nudge(set, rate, h.drag_delta().x / c.width());
            pp.nudge(set, int, -h.drag_delta().y / (c.height() - 14.0));
        }
    }
}

fn enveloper(ui: &mut egui::Ui, pp: &P, set: &mut Set) {
    let (all, _) = ui.allocate_exact_size(vec2(ui.available_width(), 170.0), Sense::hover());
    ui.add_space(6.0);
    let p = ui.painter().clone();
    let r = Rect::from_min_max(pos2(all.min.x + 70.0, all.min.y), pos2(all.max.x - 70.0, all.max.y));
    p.rect_filled(r, 6.0, look::lcd_bg());
    // the gain sliders on either side of the display
    for (n, x) in [("Attack Gain", all.min.x + 35.0), ("Release Gain", all.max.x - 35.0)] {
        let Some((prm, v)) = pp.prm(n) else { continue };
        let track = Rect::from_center_size(pos2(x, all.center().y - 8.0), vec2(4.0, all.height() - 44.0));
        let f = (v - prm.min) / (prm.max - prm.min);
        p.rect_filled(track, 2.0, look::group_bg());
        let ky = track.max.y - track.height() * f;
        p.rect_filled(Rect::from_min_max(pos2(track.min.x, ky.min(track.center().y)), pos2(track.max.x, ky.max(track.center().y))), 2.0, look::accent());
        p.circle_filled(pos2(x, ky), 6.5, Color32::from_gray(0xe0));
        p.text(pos2(x, all.max.y), Align2::CENTER_BOTTOM, format!("{n}\n{v:+.0} %"), look::regular(10.0), look::text_dim());
        let resp = ui.interact(track.expand2(vec2(14.0, 6.0)), ui.scope_id().with(("fxdisp-envgain", n)), Sense::click_and_drag());
        if resp.double_clicked() || (resp.clicked() && ui.input(|i| i.modifiers.alt)) {
            set.push((prm.id, prm.default));
        } else if let (true, Some(at)) = (resp.dragged() || resp.clicked(), resp.interact_pointer_pos()) {
            set.push((prm.id, prm.min + ((track.max.y - at.y) / track.height()).clamp(0.0, 1.0) * (prm.max - prm.min)));
        }
        let mut sv = v;
        if crate::finescroll::apply(ui, &resp, &mut sv, prm.min, prm.max) {
            set.push((prm.id, sv));
        }
    }
    // a note's level: its attack on the left, its release on the right; dim = unprocessed
    let (ag, rg) = (pp.get("Attack Gain") / 100.0, pp.get("Release Gain") / 100.0);
    let at_w = 0.08 + 0.37 * (pp.get("Attack Time") / 200.0).clamp(0.0, 1.0);
    let rel_w = 0.1 + 0.35 * ((pp.get("Release Time").max(1.0)).ln() / 5000f32.ln()).clamp(0.0, 1.0);
    let base = |t: f32| -> f32 { if t < 0.03 { t / 0.03 } else if t < 0.5 { 0.45 + 0.55 * (-(t - 0.03) * 9.0).exp() } else { 0.45 * (-(t - 0.5) * 7.0).exp() } };
    let shaped = |t: f32| -> f32 {
        let b = base(t);
        if t < 0.5 {
            b * (1.0 + ag * (1.0 - (t / at_w).min(1.0)))
        } else {
            b * (1.0 + rg * ((t - 0.5) / rel_w).min(1.0))
        }
    };
    let inner = r.shrink(10.0);
    let pt = |t: f32, y: f32| pos2(inner.min.x + inner.width() * t, inner.max.y - inner.height() * (y / 2.0).clamp(0.0, 1.0));
    p.line_segment([pos2(r.center().x, r.min.y), pos2(r.center().x, r.max.y)], Stroke::new(1.0, Color32::from_white_alpha(20)));
    p.text(r.left_top() + vec2(8.0, 6.0), Align2::LEFT_TOP, "Attack", look::regular(10.0), look::text_dim());
    p.text(r.right_top() + vec2(-8.0, 6.0), Align2::RIGHT_TOP, "Release", look::regular(10.0), look::text_dim());
    line(&p, (0..=200).map(|i| pt(i as f32 / 200.0, base(i as f32 / 200.0))).collect(), Color32::from_white_alpha(50), 1.0);
    line(&p, (0..=200).map(|i| pt(i as f32 / 200.0, shaped(i as f32 / 200.0))).collect(), look::accent(), 1.8);
}

/// Exciter, SubBass, Spectral Gate, Stereo Spread and Phaser: what the settings do along the
/// frequency axis.
fn spectrum(ui: &mut egui::Ui, pp: &P, set: &mut Set) {
    let (r, p) = panel(ui, 130.0);
    let (lo, hi) = if pp.name == "SubBass" { (20.0, 500.0) } else { (20.0, 20000.0) };
    freq_axis(&p, r, lo, hi);
    let inner_h = r.height() - 16.0;
    match pp.name {
        "Exciter" => {
            let x = fx(r, pp.get("Frequency"), lo, hi);
            let hgt = inner_h * (0.15 + 0.85 * pp.get("Harmonics") / 100.0);
            p.rect_filled(Rect::from_min_max(pos2(x, r.max.y - 14.0 - hgt), pos2(r.max.x, r.max.y - 14.0)), 0.0, Color32::from_rgba_unmultiplied(0x4c, 0xd9, 0x64, 40));
            p.line_segment([pos2(x, r.min.y), pos2(x, r.max.y)], Stroke::new(2.0, GREEN));
            let resp = ui.interact(Rect::from_min_max(pos2(x - 8.0, r.min.y), pos2(x + 8.0, r.max.y)), ui.scope_id().with("fxdisp-exc"), Sense::click_and_drag()).on_hover_cursor(egui::CursorIcon::ResizeHorizontal);
            if resp.dragged() {
                let f = pp.get("Frequency") * (hi / lo).powf(resp.drag_delta().x / r.width());
                pp.put(set, "Frequency", f);
            }
        }
        "SubBass" => {
            for (k, (c, bw, title, col)) in [("High Center", "High Bandwidth", "High", BLUE), ("Low Center", "Low Bandwidth", "Low", GREEN)].into_iter().enumerate() {
                let (cf, b) = (pp.get(c), pp.get(bw));
                let pts: Vec<Pos2> = (0..=120)
                    .map(|i| {
                        let f = lo * (hi / lo).powf(i as f32 / 120.0);
                        let d = (f / cf).log2() / (b * 0.5).max(0.05);
                        pos2(fx(r, f, lo, hi), r.max.y - 14.0 - inner_h * 0.85 * (-0.5 * d * d).exp())
                    })
                    .collect();
                line(&p, pts, col, 1.6);
                p.text(pos2(fx(r, cf, lo, hi), r.min.y + 4.0 + 11.0 * k as f32), Align2::CENTER_TOP, title, look::regular(10.0), col);
            }
        }
        "Spectral Gate" => {
            let (cf, bw) = (pp.get("Center Frequency"), pp.get("Bandwidth"));
            let (x0, x1) = (fx(r, (cf - bw * 0.5).max(lo), lo, hi), fx(r, (cf + bw * 0.5).min(hi), lo, hi));
            let band = Rect::from_min_max(pos2(x0, r.min.y), pos2(x1.max(x0 + 2.0), r.max.y - 14.0));
            p.rect_filled(band, 0.0, Color32::from_rgba_unmultiplied(0x3a, 0x9c, 0xf6, 60));
            for x in [band.min.x, band.max.x] {
                p.line_segment([pos2(x, r.min.y), pos2(x, r.max.y - 14.0)], Stroke::new(1.5, BLUE));
            }
            let xc = fx(r, cf, lo, hi);
            p.line_segment([pos2(xc, r.min.y), pos2(xc, r.max.y - 14.0)], Stroke::new(1.0, Color32::from_white_alpha(90)));
            let resp = ui.interact(band, ui.scope_id().with("fxdisp-sg"), Sense::click_and_drag());
            if resp.dragged() {
                pp.put(set, "Center Frequency", cf * (hi / lo).powf(resp.drag_delta().x / r.width()));
            }
        }
        "Stereo Spread" => {
            // the engine's bands: alternately to the left (upper half) and the right (lower)
            let n = pp.get("Order").round().clamp(2.0, 12.0) as usize;
            let (flo, fhi) = (pp.get("Lower Frequency"), pp.get("Upper Frequency"));
            let (il, iu) = (pp.get("Lower Intensity") / 100.0, pp.get("Upper Intensity") / 100.0);
            let mid = r.min.y + inner_h * 0.5;
            p.line_segment([pos2(r.min.x, mid), pos2(r.max.x, mid)], Stroke::new(1.0, Color32::from_white_alpha(40)));
            p.text(pos2(r.min.x + 6.0, r.min.y + 4.0), Align2::LEFT_TOP, "L", look::regular(10.0), look::text_dim());
            p.text(pos2(r.min.x + 6.0, r.max.y - 18.0), Align2::LEFT_BOTTOM, "R", look::regular(10.0), look::text_dim());
            for k in 0..n {
                let (f0, f1) = (flo * (fhi / flo).powf(k as f32 / n as f32), flo * (fhi / flo).powf((k + 1) as f32 / n as f32));
                let int = il + (iu - il) * k as f32 / (n - 1).max(1) as f32;
                let hgt = (inner_h * 0.5 - 6.0) * int;
                let (x0, x1) = (fx(r, f0, lo, hi) + 1.0, fx(r, f1, lo, hi) - 1.0);
                let bar = if k % 2 == 0 { Rect::from_min_max(pos2(x0, mid - hgt), pos2(x1, mid)) } else { Rect::from_min_max(pos2(x0, mid), pos2(x1, mid + hgt)) };
                p.rect_filled(bar, 1.0, if k % 2 == 0 { BLUE } else { GREEN });
            }
        }
        _ => {
            // Phaser: the sweep range, green, between Floor and Ceiling
            let (fl, ce) = (pp.get("Sweep Floor"), pp.get("Sweep Ceiling"));
            let (x0, x1) = (fx(r, fl.min(ce), lo, hi), fx(r, fl.max(ce), lo, hi));
            let area = Rect::from_min_max(pos2(x0, r.min.y + 8.0), pos2(x1.max(x0 + 4.0), r.max.y - 16.0));
            p.rect_filled(area, 3.0, Color32::from_rgba_unmultiplied(0x4c, 0xd9, 0x64, 70));
            let k = |d: f32| (hi / lo).powf(d / r.width());
            let mid = ui.interact(area.shrink2(vec2(6.0, 0.0)), ui.scope_id().with("fxdisp-ph-area"), Sense::click_and_drag()).on_hover_cursor(egui::CursorIcon::Grab);
            if mid.dragged() {
                // the whole range moves; it stops when either end reaches the axis' end
                let m = k(mid.drag_delta().x).clamp(20.0 / fl.min(ce), 20000.0 / fl.max(ce));
                pp.put(set, "Sweep Floor", fl * m);
                pp.put(set, "Sweep Ceiling", ce * m);
            }
            for (n, x, v) in [("Sweep Floor", x0, fl), ("Sweep Ceiling", x1, ce)] {
                p.line_segment([pos2(x, area.min.y), pos2(x, area.max.y)], Stroke::new(2.0, GREEN));
                let e = ui.interact(Rect::from_min_max(pos2(x - 6.0, area.min.y), pos2(x + 6.0, area.max.y)), ui.scope_id().with(("fxdisp-ph", n)), Sense::click_and_drag()).on_hover_cursor(egui::CursorIcon::ResizeHorizontal);
                if e.dragged() {
                    pp.put(set, n, v * k(e.drag_delta().x));
                }
            }
        }
    }
}

/// An envelope (optional delay, attack, decay to the sustain level, optional hold, release)
/// with a handle at each corner: sideways is the time, up / down on the decay handle the level.
fn envelope(ui: &mut egui::Ui, pp: &P, set: &mut Set, delay: Option<&str>, hold: Option<&str>) {
    let (r, p) = panel(ui, 140.0);
    let inner = r.shrink2(vec2(14.0, 14.0));
    let (d, a, dc, s, rl) = (delay.map_or(0.0, |n| pp.get(n)), pp.get("Attack"), pp.get("Decay"), pp.get("Sustain") / 100.0, pp.get("Release"));
    // (without a Hold time the sustain is drawn as a fixed stretch)
    let h = hold.map(|n| pp.get(n));
    let hw = h.unwrap_or((a + dc + rl).max(200.0) * 0.25);
    let total = (d + a + dc + hw + rl).max(100.0);
    let x = |t: f32| inner.min.x + inner.width() * t / total;
    let y = |v: f32| inner.max.y - inner.height() * v;
    let pts = vec![pos2(x(0.0), y(0.0)), pos2(x(d), y(0.0)), pos2(x(d + a), y(1.0)), pos2(x(d + a + dc), y(s)), pos2(x(d + a + dc + hw), y(s)), pos2(x(total), y(0.0))];
    line(&p, pts.clone(), look::accent(), 1.8);
    let ms = |dx: f32| dx * total / inner.width();
    let mut drag = |ui: &mut egui::Ui, key: &str, at: Pos2, time: Option<&str>, level: bool| {
        let resp = handle(ui, key, at, Color32::WHITE);
        if resp.dragged() {
            if let Some((prm, v)) = time.and_then(|n| pp.prm(n)) {
                set.push((prm.id, (v + ms(resp.drag_delta().x)).clamp(prm.min, prm.max)));
            }
            if level {
                pp.put(set, "Sustain", (s - resp.drag_delta().y / inner.height()) * 100.0);
            }
        }
    };
    if delay.is_some() {
        drag(ui, "env-delay", pts[1], delay, false);
    }
    drag(ui, "env-attack", pts[2], Some("Attack"), false);
    drag(ui, "env-decay", pts[3], Some("Decay"), true);
    if hold.is_some() {
        drag(ui, "env-hold", pts[4], hold, false);
    }
    drag(ui, "env-release", pts[5], Some("Release"), false);
}

/// The modulation range of the Cutoff knob in percent of its travel: (lowest, highest) the cutoff
/// reaches with the LFO and the envelope at their current amounts (the knob's arc).
pub fn cutoff_range(cutoff: f32, lfo_pct: f32, lfo_on: bool, env_pct: f32, env_on: bool) -> (f32, f32) {
    // (the filter's octaves per unit: the LFO swings +-5 octaves at 100 %, the envelope pushes 6)
    let span = 1000f32.log2();
    let lfo = if lfo_on { lfo_pct.abs() / 100.0 * 5.0 / span * 100.0 } else { 0.0 };
    let env = if env_on { env_pct / 100.0 * 6.0 / span * 100.0 } else { 0.0 };
    let (lo, hi) = (cutoff - lfo + env.min(0.0), cutoff + lfo + env.max(0.0));
    (lo.clamp(0.0, 100.0), hi.clamp(0.0, 100.0))
}

/// The Cutoff knob with an arc around it for the modulation range and a dot for the real-time
/// modulation.
fn cutoff_knob(ui: &mut egui::Ui, pp: &P, live: &Live, set: &mut Set) {
    let Some((prm, mut v)) = pp.prm("Cutoff") else { return };
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 96.0), Sense::hover());
    let kr = Rect::from_center_size(r.center(), vec2(72.0, 88.0));
    let prm2 = prm.clone();
    if crate::widgets::knob(ui, kr, ui.scope_id().with("af-cutoff"), &mut v, prm.min, prm.max, prm.default, prm.name, &|x| text_of(&prm2, x)) {
        set.push((prm.id, v));
    }
    // (the knob's own geometry: widgets::knob_ex)
    let d = kr.width().min(kr.height() - 18.0) - 4.0;
    let c = pos2(kr.center().x, kr.min.y + d / 2.0 + 2.0);
    let rad = d / 2.0 + 4.0;
    let start = std::f32::consts::PI * (0.5 + 1.0 / 6.0);
    let sweep = std::f32::consts::PI * 5.0 / 3.0;
    let at = |pct: f32, rr: f32| {
        let a = start + sweep * (pct / 100.0).clamp(0.0, 1.0);
        c + vec2(a.cos(), a.sin()) * rr
    };
    let (lo, hi) = cutoff_range(v, pp.get("LFO"), pp.on("LFO On"), pp.get("Envelope"), pp.on("Envelope On"));
    if hi > lo + 0.5 {
        let n = 24;
        let pts: Vec<Pos2> = (0..=n).map(|k| at(lo + (hi - lo) * k as f32 / n as f32, rad)).collect();
        ui.painter().add(egui::Shape::line(pts, Stroke::new(3.0, BLUE)));
    }
    if let Some(m) = live.get("Cutoff Mod") {
        ui.painter().circle_filled(at(m, rad), 3.5, GREEN);
        ui.ctx().request_repaint_after(std::time::Duration::from_millis(40));
    }
}

fn autofilter(ui: &mut egui::Ui, pp: &P, live: &Live, set: &mut Set) {
    let sect = |ui: &mut egui::Ui, title: &str, body: &mut dyn FnMut(&mut egui::Ui)| {
        crate::keyswin::group(ui, title, |ui| {
            ui.set_width(ui.available_width());
            body(ui)
        });
        ui.add_space(6.0);
    };
    let filter = ["Filter On", "Cutoff", "Resonance", "Fatness", "Slope", "State Variable"];
    let env = ["Envelope On", "Threshold", "Envelope", "Env Retrigger", "Dynamic"];
    let adsr = ["Attack", "Decay", "Sustain", "Release"];
    let dist = ["Distortion On", "Distortion Input", "Pre Mode", "Distortion Output", "Post Mode"];
    let lfo_a = ["LFO On", "LFO", "LFO Rate", "LFO Sync"];
    let lfo_b = ["Stereo Phase", "LFO Retrigger", "LFO Waveform", "Pulse Width"];
    sect(ui, "Filter", &mut |ui| {
        cutoff_knob(ui, pp, live, set);
        let others: Vec<&str> = filter.iter().copied().filter(|n| *n != "Cutoff").collect();
        rows(ui, pp, set, &others, "af-filter");
    });
    sect(ui, "Envelope", &mut |ui| {
        envelope(ui, pp, set, None, None);
        fields(ui, pp, set, &adsr);
        rows(ui, pp, set, &env, "af-env");
    });
    sect(ui, "Distortion", &mut |ui| rows(ui, pp, set, &dist, "af-dist"));
    sect(ui, "LFO", &mut |ui| {
        rows(ui, pp, set, &lfo_a, "af-lfo");
        // Sync Phase only means something while the LFO is synced: dimmed otherwise
        ui.add_enabled_ui(pp.on("LFO Sync"), |ui| rows(ui, pp, set, &["LFO Sync Phase"], "af-lfo-ph"));
        rows(ui, pp, set, &lfo_b, "af-lfo2");
    });
    sect(ui, "Output", &mut |ui| {
        let used: Vec<&str> = filter.iter().chain(&env).chain(&adsr).chain(&dist).chain(&lfo_a).chain(&lfo_b).chain(&["LFO Sync Phase"]).copied().collect();
        rest(ui, pp, set, &used);
    });
}

fn multipressor(ui: &mut egui::Ui, pp: &P, live: &Live, set: &mut Set) {
    const XO: [&str; 3] = ["Xover Frequency 1/2", "Xover Frequency 2/3", "Xover Frequency 3/4"];
    let (lo, hi) = (20.0f32, 20000.0f32);
    let (all, _) = ui.allocate_exact_size(vec2(ui.available_width(), 330.0), Sense::hover());
    ui.add_space(6.0);
    let p = ui.painter().clone();
    // the output parameters at the right, the display and the bands' meters at the left
    let out_w = 190.0;
    let r = Rect::from_min_max(all.min, pos2(all.max.x - out_w - 10.0, all.min.y + 180.0));
    p.rect_filled(r, 6.0, look::lcd_bg());
    let dp = p.with_clip_rect(r);
    freq_axis(&dp, r, lo, hi);
    let zero = r.center().y - 6.0;
    let dbh = (r.height() * 0.5 - 14.0) / 24.0;
    dp.line_segment([pos2(r.min.x, zero), pos2(r.max.x, zero)], Stroke::new(1.0, Color32::from_white_alpha(50)));
    dp.text(pos2(r.min.x + 4.0, zero - 2.0), Align2::LEFT_BOTTOM, "0 dB", look::regular(9.0), look::text_dim());
    let xf: [f32; 3] = std::array::from_fn(|k| pp.get(XO[k]));
    let edge = |k: usize| -> f32 { if k == 0 { r.min.x } else if k == 4 { r.max.x } else { fx(r, xf[k - 1], lo, hi) } };
    for b in 0..4 {
        let n = |w: &str| format!("Band {} {w}", b + 1);
        let (x0, x1) = (edge(b), edge(b + 1));
        let live_on = pp.on(&n("On")) && !pp.on(&n("Bypass"));
        let makeup = pp.get(&n("Make Up"));
        // the band's whole gain change (compression, expansion, Auto Gain and make-up) from 0 dB
        let change = live.get(leak_name(b, 0)).unwrap_or(makeup);
        let y = zero - change.clamp(-24.0, 24.0) * dbh;
        dp.rect_filled(Rect::from_min_max(pos2(x0 + 2.0, y.min(zero)), pos2(x1 - 2.0, y.max(zero))), 2.0, if live_on { Color32::from_rgba_unmultiplied(0x3a, 0x9c, 0xf6, 150) } else { Color32::from_white_alpha(24) });
        dp.text(pos2((x0 + x1) * 0.5, r.min.y + r.height() * 0.5 - 6.0), Align2::CENTER_CENTER, format!("{}", b + 1), look::bold(18.0), if live_on { look::text() } else { look::text_dim() });
        // the make-up bar: drag it up or down
        let my = zero - makeup.clamp(-24.0, 24.0) * dbh;
        dp.line_segment([pos2(x0 + 2.0, my), pos2(x1 - 2.0, my)], Stroke::new(2.0, Color32::WHITE));
        let bar = ui.interact(Rect::from_min_max(pos2(x0 + 8.0, my - 6.0), pos2(x1 - 8.0, my + 6.0)), ui.scope_id().with(("mp-makeup", b)), Sense::click_and_drag()).on_hover_cursor(egui::CursorIcon::ResizeVertical);
        if bar.dragged() {
            pp.put(set, &n("Make Up"), makeup - bar.drag_delta().y / dbh);
        }
        // the band's right edge: the crossover to the next band
        if b < 3 {
            dp.line_segment([pos2(x1, r.min.y), pos2(x1, r.max.y - 14.0)], Stroke::new(1.5, Color32::from_white_alpha(120)));
            let e = ui.interact(Rect::from_min_max(pos2(x1 - 6.0, r.min.y), pos2(x1 + 6.0, r.max.y - 14.0)), ui.scope_id().with(("mp-xover", b)), Sense::click_and_drag()).on_hover_cursor(egui::CursorIcon::ResizeHorizontal);
            if e.dragged() {
                pp.put(set, XO[b], xf[b] * (hi / lo).powf(e.drag_delta().x / r.width()));
            }
        }
    }
    // each band's level meter (input left, output right) with the two threshold arrows
    let mr = Rect::from_min_max(pos2(all.min.x, r.max.y + 10.0), pos2(r.max.x, all.max.y));
    let bw = mr.width() / 4.0;
    for b in 0..4 {
        let n = |w: &str| format!("Band {} {w}", b + 1);
        let c = Rect::from_min_size(pos2(mr.min.x + bw * b as f32, mr.min.y), vec2(bw, mr.height()));
        p.text(pos2(c.center().x, c.min.y), Align2::CENTER_TOP, format!("Band {}", b + 1), look::regular(10.0), look::text_dim());
        let m = Rect::from_min_max(pos2(c.center().x - 12.0, c.min.y + 16.0), pos2(c.center().x + 12.0, c.max.y - 4.0));
        let (i, o) = (live.get(leak_name(b, 1)).unwrap_or(-120.0), live.get(leak_name(b, 2)).unwrap_or(-120.0));
        vbar(&p, Rect::from_min_max(m.min, pos2(m.center().x - 1.0, m.max.y)), i, -60.0, 0.0, level_col(i));
        vbar(&p, Rect::from_min_max(pos2(m.center().x + 1.0, m.min.y), m.max), o, -60.0, 0.0, level_col(o));
        for (k, (w, col)) in [("Comp. Threshold", Color32::from_rgb(0xe8, 0xc0, 0x30)), ("Exp. Threshold", BLUE)].into_iter().enumerate() {
            let v = pp.get(&n(w));
            let y = m.max.y - m.height() * ((v + 60.0) / 60.0).clamp(0.0, 1.0);
            let tip = pos2(m.min.x - 3.0, y);
            p.add(egui::Shape::convex_polygon(vec![tip, tip + vec2(-9.0, -5.0), tip + vec2(-9.0, 5.0)], col, Stroke::NONE));
            p.text(tip + vec2(-13.0, 0.0), Align2::RIGHT_CENTER, format!("{v:.0}"), look::regular(9.0), look::text_dim());
            let a = ui.interact(Rect::from_min_max(tip + vec2(-34.0, -6.0), tip + vec2(0.0, 6.0)), ui.scope_id().with(("mp-thr", b, k)), Sense::click_and_drag()).on_hover_cursor(egui::CursorIcon::ResizeVertical);
            if a.dragged() {
                pp.put(set, &n(w), v - a.drag_delta().y * 60.0 / m.height());
            }
        }
    }
    // the output side: its level meter and the output parameters
    let or = Rect::from_min_max(pos2(all.max.x - out_w, all.min.y), all.max);
    p.rect_filled(or, 6.0, look::group_bg());
    p.text(or.left_top() + vec2(10.0, 8.0), Align2::LEFT_TOP, "Output", look::semibold(11.0), look::text_dim());
    let out = live.get("Output").unwrap_or(-120.0);
    let om = Rect::from_min_max(pos2(or.max.x - 30.0, or.min.y + 30.0), pos2(or.max.x - 14.0, or.max.y - 24.0));
    vbar(&p, om, out, -60.0, 0.0, level_col(out));
    p.text(pos2(om.center().x, or.max.y - 6.0), Align2::CENTER_BOTTOM, if out <= -119.0 { "−∞".into() } else { format!("{out:.1}") }, look::regular(10.0), look::text());
    let mut y = or.min.y + 32.0;
    let out_names = ["Auto Gain", "Lookahead", "Output Gain", "Peak Limit On", "Peak Limit"];
    for n in out_names {
        let Some((prm, mut v)) = pp.prm(n) else { continue };
        p.text(pos2(or.min.x + 10.0, y), Align2::LEFT_TOP, prm.name, look::regular(10.0), look::text_dim());
        let slot = Rect::from_min_size(pos2(or.min.x + 10.0, y + 14.0), vec2(96.0, 20.0));
        if prm.unit == Unit::Menu {
            p.rect_filled(slot, 3.0, look::lcd_bg());
            if let Some(k) = crate::widgets::choice_slot(ui, slot, ui.scope_id().with(("mp-out", prm.id)), v.round().max(0.0) as usize, prm.choices) {
                set.push((prm.id, k as f32));
            }
        } else if prm.unit == Unit::OnOff {
            let mut on = v >= 0.5;
            if crate::widgets::check_slot(ui, Rect::from_min_size(slot.min, vec2(24.0, 20.0)), ui.scope_id().with(("mp-out", prm.id)), &mut on) {
                set.push((prm.id, if on { 1.0 } else { 0.0 }));
            }
        } else {
            p.rect_filled(slot, 3.0, look::lcd_bg());
            let prm2 = prm.clone();
            if crate::widgets::value_slot(ui, slot, ui.scope_id().with(("mp-out", prm.id)), &mut v, prm.min, prm.max, prm.default, (prm.max - prm.min) / 200.0, &|x| text_of(&prm2, x)) {
                set.push((prm.id, v));
            }
        }
        y += 46.0;
    }
    let mut used: Vec<&str> = out_names.to_vec();
    used.extend(XO);
    rest(ui, pp, set, &used);
}

/// The Multipressor's readout names (band 0–3; 0 change, 1 input, 2 output).
fn leak_name(b: usize, k: usize) -> &'static str {
    const N: [[&str; 3]; 4] = [["Band 1 Change", "Band 1 In", "Band 1 Out"], ["Band 2 Change", "Band 2 In", "Band 2 Out"], ["Band 3 Change", "Band 3 In", "Band 3 Out"], ["Band 4 Change", "Band 4 In", "Band 4 Out"]];
    N[b][k]
}

fn adaptive(ui: &mut egui::Ui, pp: &P, live: &Live, slot: (usize, usize), set: &mut Set) {
    let (r, p) = panel(ui, 220.0);
    // the highest values since the last click on a Margin field
    let mid = egui::Id::unique(("fxdisp-al-margin", slot));
    let mut margin: [f32; 3] = ui.data(|d| d.get_temp(mid)).unwrap_or([-120.0, 0.0, -120.0]);
    let get = |n: &str| live.get(n).unwrap_or(-120.0);
    let (il, ir, ol, orr) = (get("Input L"), get("Input R"), get("Output L"), get("Output R"));
    let red = live.get("Reduction").unwrap_or(0.0).abs();
    margin[0] = margin[0].max(il.max(ir));
    margin[1] = margin[1].max(red);
    margin[2] = margin[2].max(ol.max(orr));
    let w = r.width() / 3.0;
    for (k, title) in ["Input", "Reduction", "Output"].into_iter().enumerate() {
        let c = Rect::from_min_size(pos2(r.min.x + w * k as f32, r.min.y), vec2(w, r.height()));
        p.text(pos2(c.center().x, c.min.y + 6.0), Align2::CENTER_TOP, title, look::regular(11.0), look::text_dim());
        let m = Rect::from_min_max(pos2(c.center().x - 14.0, c.min.y + 26.0), pos2(c.center().x + 14.0, c.max.y - 40.0));
        if k == 1 {
            // gain reduction grows downwards from the top
            p.rect_filled(m, 2.0, look::group_bg());
            let f = (red / 24.0).clamp(0.0, 1.0);
            p.rect_filled(Rect::from_min_max(m.min, pos2(m.max.x, m.min.y + m.height() * f)), 2.0, Color32::from_rgb(0xe8, 0xc0, 0x30));
        } else {
            let (a, b) = if k == 0 { (il, ir) } else { (ol, orr) };
            vbar(&p, Rect::from_min_max(m.min, pos2(m.center().x - 1.0, m.max.y)), a, -60.0, 6.0, level_col(a));
            vbar(&p, Rect::from_min_max(pos2(m.center().x + 1.0, m.min.y), m.max), b, -60.0, 6.0, level_col(b));
        }
        // the Margin field: a click resets it
        let f = Rect::from_center_size(pos2(c.center().x, c.max.y - 18.0), vec2(72.0, 20.0));
        let resp = ui.interact(f, ui.scope_id().with(("fxdisp-al-m", k)), Sense::click());
        p.rect_filled(f, 3.0, if resp.hovered() { look::button_on() } else { look::group_bg() });
        let v = margin[k];
        let txt = if k == 1 { format!("−{v:.1} dB") } else if v <= -119.0 { "−∞ dB".into() } else { format!("{v:+.1} dB") };
        p.text(f.center(), Align2::CENTER_CENTER, txt, look::regular(11.0), if k != 1 && v > 0.0 { look::record_red() } else { look::text() });
        if resp.clicked() {
            margin[k] = if k == 1 { 0.0 } else { -120.0 };
        }
        resp.on_hover_text("Margin: the highest value so far. Click to reset.");
    }
    ui.data_mut(|d| d.insert_temp(mid, margin));
    // Lookahead (red while under the optimal value), Optimal Lookahead (worked out) and Apply
    let la = pp.get("Lookahead");
    let opt = live.get("Optimal Lookahead").unwrap_or_else(|| if pp.on("True Peak Detection") { 256000.0 / 48000.0 } else { 128000.0 / 48000.0 });
    let (row, _) = ui.allocate_exact_size(vec2(ui.available_width(), 26.0), Sense::hover());
    let p = ui.painter().clone();
    let name_w = (row.width() * 0.34).min(200.0);
    p.text(pos2(row.min.x + name_w, row.center().y), Align2::RIGHT_CENTER, "Lookahead", look::regular(12.0), look::text_dim());
    p.text(pos2(row.min.x + name_w + 12.0, row.center().y), Align2::LEFT_CENTER, format!("{la:.1} ms"), look::regular(12.0), if la + 0.005 < opt { look::record_red() } else { look::text() });
    p.text(pos2(row.min.x + name_w + 150.0, row.center().y), Align2::RIGHT_CENTER, "Optimal", look::regular(12.0), look::text_dim());
    p.text(pos2(row.min.x + name_w + 158.0, row.center().y), Align2::LEFT_CENTER, format!("{opt:.1} ms"), look::regular(12.0), look::text());
    let b = Rect::from_min_size(pos2(row.min.x + name_w + 220.0, row.min.y + 2.0), vec2(60.0, 22.0));
    let resp = ui.interact(b, ui.scope_id().with("fxdisp-al-apply"), Sense::click());
    p.rect_filled(b, 5.0, if resp.hovered() { look::button_on() } else { look::group_bg() });
    p.text(b.center(), Align2::CENTER_CENTER, "Apply", look::regular(12.0), look::text());
    if resp.clicked() {
        pp.put(set, "Lookahead", opt);
    }
    rest(ui, pp, set, &[]);
}

/// The legacy DeEsser: Detector at the left, Suppressor at the right, and between them the two
/// displays, Smoothing and the Activity LED.
fn deesser(ui: &mut egui::Ui, pp: &P, live: &Live, set: &mut Set) {
    let active = live.get("Activity").unwrap_or(0.0) > 0.5;
    ui.columns(3, |c| {
        c[0].label(egui::RichText::new("Detector").size(11.0).strong().color(look::text_dim()));
        rows(&mut c[0], pp, set, &["Detector Frequency", "Detector Sensitivity", "Monitor"], "de-det");
        for (n, title, col) in [("Detector Frequency", "Detector", GREEN), ("Suppressor Frequency", "Suppressor", BLUE)] {
            let (r, p) = panel(&mut c[1], 64.0);
            let f = pp.get(n);
            p.text(r.left_top() + vec2(6.0, 4.0), Align2::LEFT_TOP, title, look::regular(9.0), look::text_dim());
            // the range worked on: a band around the frequency
            let pts: Vec<Pos2> = (0..=80)
                .map(|i| {
                    let q = 500.0 * 40f32.powf(i as f32 / 80.0);
                    let d = (q / f).log2() / 0.6;
                    pos2(fx(r, q, 500.0, 20000.0), r.max.y - 6.0 - (r.height() - 22.0) * (-0.5 * d * d).exp())
                })
                .collect();
            line(&p, pts, col, 1.6);
        }
        rows(&mut c[1], pp, set, &["Smoothing"], "de-sm");
        let (r, _) = c[1].allocate_exact_size(vec2(c[1].available_width(), 20.0), Sense::hover());
        c[1].painter().circle_filled(pos2(r.center().x - 30.0, r.center().y), 5.0, if active { Color32::from_rgb(0xff, 0x45, 0x3a) } else { Color32::from_rgb(0x50, 0x20, 0x20) });
        c[1].painter().text(pos2(r.center().x - 20.0, r.center().y), Align2::LEFT_CENTER, "Activity", look::regular(11.0), look::text_dim());
        c[2].label(egui::RichText::new("Suppressor").size(11.0).strong().color(look::text_dim()));
        rows(&mut c[2], pp, set, &["Suppressor Frequency", "Strength"], "de-sup");
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every plug-in listed here exists, and the parameters the displays read are its own.
    #[test]
    fn displays_name_real_parameters() {
        let need: &[(&str, &[&str])] = &[
            ("Bitcrusher", &["Clip Level"]),
            ("Tremolo", &["Depth", "Symmetry", "Smoothing", "Stereophase", "Offset"]),
            ("Ensemble", &["LFO 1 Rate", "LFO 1 Intensity", "LFO 2 Rate", "LFO 2 Intensity", "Random Rate", "Random Intensity", "LFO 1", "LFO 2", "Random"]),
            ("Enveloper", &["Attack Gain", "Release Gain", "Attack Time", "Release Time"]),
            ("Exciter", &["Frequency", "Harmonics"]),
            ("SubBass", &["High Center", "High Bandwidth", "Low Center", "Low Bandwidth"]),
            ("Spectral Gate", &["Center Frequency", "Bandwidth"]),
            ("Stereo Spread", &["Order", "Lower Frequency", "Upper Frequency", "Lower Intensity", "Upper Intensity"]),
            ("Phaser", &["Sweep Floor", "Sweep Ceiling"]),
            ("Ringshifter", &["LFO", "LFO Symmetry", "LFO Smooth"]),
            ("EnVerb", &["Predelay", "Attack", "Decay", "Sustain", "Hold", "Release"]),
            ("AutoFilter", &["Attack", "Decay", "Sustain", "Release", "LFO Sync", "LFO Sync Phase", "Filter On", "Envelope On", "Distortion On", "LFO On", "Main Out"]),
            ("Multipressor", &["Xover Frequency 1/2", "Xover Frequency 2/3", "Xover Frequency 3/4", "Band 1 Make Up", "Band 4 Comp. Threshold", "Band 2 Exp. Threshold", "Band 3 On", "Band 1 Bypass", "Auto Gain", "Lookahead", "Output Gain", "Peak Limit On", "Peak Limit"]),
            ("Adaptive Limiter", &["Lookahead", "True Peak Detection"]),
            ("DeEsser", &["Detector Frequency", "Detector Sensitivity", "Monitor", "Suppressor Frequency", "Strength", "Smoothing"]),
            ("Denoiser", &["Threshold", "Reduce", "Transition"]),
            ("Fat EQ", &["Band 1 On", "Band 5 On", "Master Gain"]),
            ("GoldVerb", &["Room Shape", "Room Size", "Stereo Base", "High Cut", "Density", "Reverb Time"]),
            ("PlatinumVerb", &["Room Shape", "Room Size", "Stereo Base", "High Cut", "Density", "Reverb Time"]),
            ("Silver Gate", &["Lookahead", "Threshold", "Attack", "Hold", "Release"]),
            ("Single Band EQ", &["Mode", "Frequency", "Gain", "Slope", "Q Factor"]),
        ];
        for n in NAMES {
            assert!(lg_fx::by_logic_name(n, 48000.0).is_some(), "{n}");
        }
        for (n, names) in need {
            let fx = lg_fx::by_logic_name(n, 48000.0).unwrap();
            for want in *names {
                assert!(fx.params().iter().any(|p| p.name == *want), "{n}: {want}");
            }
        }
    }

    /// The meters' readouts come from the engines.
    #[test]
    fn meters_have_readouts() {
        let mut l = vec![0.5f32; 4800];
        let mut r = l.clone();
        let mut m = lg_fx::by_logic_name("Multipressor", 48000.0).unwrap();
        m.process(&mut l, &mut r);
        let ro = m.readouts();
        for b in 0..4 {
            for k in 0..3 {
                assert!(ro.iter().any(|x| x.0 == leak_name(b, k)));
            }
        }
        assert!(ro.iter().any(|x| x.0 == "Output" && x.1 > -60.0));
        let mut a = lg_fx::by_logic_name("Adaptive Limiter", 48000.0).unwrap();
        let (mut l, mut r) = (vec![0.5f32; 4800], vec![0.25f32; 4800]);
        a.process(&mut l, &mut r);
        let ro = a.readouts();
        let get = |n: &str| ro.iter().find(|x| x.0 == n).unwrap().1;
        assert!((get("Input L") + 6.02).abs() < 0.2 && (get("Input R") + 12.04).abs() < 0.2);
        assert!(get("Output L") > -30.0);
        // the optimal lookahead follows True Peak Detection and isn't a parameter
        let o = get("Optimal Lookahead");
        assert!((o - 128000.0 / 48000.0).abs() < 1e-3);
        let tp = a.params().iter().find(|p| p.name == "True Peak Detection").unwrap().id;
        a.set(tp, 1.0);
        assert!(a.readouts().iter().any(|x| x.0 == "Optimal Lookahead" && x.1 > o * 1.9));
        assert!(!a.params().iter().any(|p| p.name.contains("Optimal")));
        let mut e = lg_fx::by_logic_name("Expander", 48000.0).unwrap();
        e.process(&mut l, &mut r);
        let ro = e.readouts();
        assert!(["Input", "Expansion", "Output"].iter().all(|n| ro.iter().any(|x| x.0 == *n)));
    }

    #[test]
    fn cutoff_arc_covers_the_modulation() {
        // no modulation: no range
        let (lo, hi) = cutoff_range(50.0, 0.0, true, 0.0, true);
        assert_eq!((lo, hi), (50.0, 50.0));
        // the LFO swings both ways, the envelope pushes up (or down for a negative amount)
        let (lo, hi) = cutoff_range(50.0, 20.0, true, 0.0, true);
        assert!(lo < 50.0 && hi > 50.0 && ((50.0 - lo) - (hi - 50.0)).abs() < 1e-3);
        let (lo2, hi2) = cutoff_range(50.0, 0.0, true, 30.0, true);
        assert!(lo2 == 50.0 && hi2 > 50.0);
        let (lo3, hi3) = cutoff_range(50.0, 0.0, true, -30.0, true);
        assert!(lo3 < 50.0 && hi3 == 50.0);
        // switched off: nothing
        assert_eq!(cutoff_range(50.0, 90.0, false, 90.0, false), (50.0, 50.0));
        assert_eq!(cutoff_range(95.0, 100.0, true, 0.0, true).1, 100.0);
    }
}
