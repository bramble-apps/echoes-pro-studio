//! The windows of the three guitar / bass amps, laid out as the Effects guide describes them.
//!
//! - Amp Designer: a display of the chosen cabinet on top (Tweed 4x10 shows four 10-inch
//!   speakers), the knob row below it (Gain at the left end, Bass / Mids / Treble, the effects
//!   in the centre, Presence and Master at the right end), the Model, Amp, EQ and Cabinet
//!   pop-ups at the bottom, and at the lower right the Mic pop-up with the Output slider. The
//!   mic's XY pad (a white dot: horizontal is position, vertical is distance) opens above the
//!   Mic pop-up while the pointer is there. The disclosure arrow right of Output switches to
//!   the small interface: only the microphone controls go, and Output becomes a field.
//! - Bass Amp Designer: the same, with Gain at the left, the additional EQ (graphic or
//!   parametric, shown with the EQ switch above Master) over the compressor controls in the
//!   centre, Master at the far right, the Model pop-up at the lower left, the Amp / Direct Box
//!   buttons and the blend slider at the bottom. The Model pop-up picks an amp, a cabinet and a
//!   microphone together (some with the compressor and EQ on).
//! - Guitar Amp Pro: Amp, EQ and Speaker pop-ups at the top centre (the link buttons between
//!   them), the knobs in a V, the Effects with their red On buttons, the Microphone Position and
//!   Type, and the Output slider at the bottom.

#[allow(unused_imports)]
use crate::menuscroll::{PopupFit as _, ResponseFit as _, UiFit as _};
use egui::{Align2, Color32, Pos2, Rect, Sense, Stroke, pos2, vec2};
use lg_dsp::{Param, Unit};

use crate::look;

type Set = Vec<(u32, f32)>;

pub const NAMES: &[&str] = &["Amp Designer", "Bass Amp Designer", "Guitar Amp Pro"];

pub fn has(name: &str) -> bool {
    NAMES.contains(&name)
}

pub fn default_size(name: &str) -> Option<egui::Vec2> {
    Some(match name {
        "Amp Designer" => vec2(720.0, 470.0),
        "Bass Amp Designer" => vec2(720.0, 560.0),
        "Guitar Amp Pro" => vec2(660.0, 580.0),
        _ => return None,
    })
}

/// A preset of the Bass Amp Designer's Model pop-up: name, Amp, Speaker, Microphone Type (indexes
/// of those menus) and whether it turns the compressor and the additional EQ on.
pub const BASS_MODELS: &[(&str, usize, usize, usize, bool)] = &[
    ("Modern 15\" Combo", 0, 0, 1, false),
    ("Modern 10\" Combo", 0, 1, 1, false),
    ("Modern 6\" Combo", 0, 2, 1, false),
    ("Modern Distant", 0, 3, 0, false),
    ("Modern 3-Way", 0, 8, 0, false),
    ("Modern 15\" Combo, Compressor and EQ", 0, 0, 1, true),
    ("Classic 8x10\" Stack", 1, 4, 2, false),
    ("Classic 8x10\" Stack, Compressor and EQ", 1, 4, 2, true),
    ("Flip-Top 1x15\" Combo", 2, 5, 1, false),
    ("Flip-Top 1x15\" Combo, Compressor and EQ", 2, 5, 1, true),
    ("Direct Box (PreAmp Out)", 3, 7, 0, false),
    ("Direct Box (PowerAmp Out)", 3, 6, 0, false),
];

/// (speakers, inches) of a cabinet's name: "Tweed 4x10" is four 10-inch speakers, "Modern 15\""
/// one 15-inch one. No speakers (0) for a direct box.
pub fn speakers_of(name: &str) -> (usize, f32) {
    if name.starts_with("Direct") || name.contains("DI Box") {
        return (0, 0.0);
    }
    for tok in name.split(' ') {
        if let Some((a, b)) = tok.split_once('x')
            && let (Ok(n), Ok(d)) = (a.parse::<usize>(), b.trim_end_matches('"').parse::<f32>())
        {
            return (n, d);
        }
        if let Some(num) = tok.strip_suffix('"')
            && let Ok(d) = num.parse::<f32>()
        {
            return (1, d);
        }
    }
    (1, 12.0)
}

/// Columns and rows the speakers sit in.
pub fn speaker_grid(n: usize) -> (usize, usize) {
    match n {
        0 | 1 => (1, 1),
        2 => (2, 1),
        3 => (3, 1),
        4 => (2, 2),
        6 => (3, 2),
        8 => (4, 2),
        n => (n.div_ceil(2), 2),
    }
}

struct A<'a> {
    params: &'a [Param],
    values: &'a [f32],
    set: &'a mut Set,
    id: egui::Id,
}

fn shown(p: &Param, v: f32) -> String {
    match p.unit {
        Unit::Db => format!("{v:+.1} dB"),
        Unit::Hz if v >= 1000.0 => format!("{:.2} kHz", v / 1000.0),
        Unit::Hz => format!("{v:.0} Hz"),
        Unit::Percent => format!("{v:.0} %"),
        Unit::Menu => p.choices.get(v.round().max(0.0) as usize).copied().unwrap_or("").to_string(),
        _ => format!("{v:.1}"),
    }
}

impl A<'_> {
    fn prm(&self, n: &str) -> Option<(&Param, f32)> {
        self.params.iter().position(|p| p.name == n).map(|i| (&self.params[i], self.values[i]))
    }
    fn get(&self, n: &str) -> f32 {
        // (a value set this frame shows at once)
        if let Some((p, _)) = self.prm(n)
            && let Some(x) = self.set.iter().rev().find(|x| x.0 == p.id)
        {
            return x.1;
        }
        self.prm(n).map_or(0.0, |x| x.1)
    }
    fn on(&self, n: &str) -> bool {
        self.get(n) >= 0.5
    }
    fn has(&self, n: &str) -> bool {
        self.prm(n).is_some()
    }
    fn put(&mut self, n: &str, v: f32) {
        if let Some((p, _)) = self.prm(n) {
            let id = p.id;
            let v = v.clamp(p.min, p.max);
            self.set.push((id, if p.unit == Unit::Menu { v.round() } else { v }));
        }
    }
    fn knob(&mut self, ui: &mut egui::Ui, at: Pos2, n: &str, label: &str) {
        let Some((p, cur)) = self.prm(n).map(|(p, v)| (p.clone(), v)) else { return };
        let r = Rect::from_min_size(at, vec2(66.0, 84.0));
        let mut v = self.get(n).clamp(p.min, p.max);
        let _ = cur;
        if crate::widgets::knob(ui, r, self.id.with(("knob", n)), &mut v, p.min, p.max, p.default, label, &|x| shown(&p, x)) {
            self.put(n, v);
        }
    }
    /// A capsule switch.
    fn switch(&mut self, ui: &mut egui::Ui, r: Rect, n: &str, label: &str) {
        if !self.has(n) {
            return;
        }
        let on = self.on(n);
        if capsule(ui, r, self.id.with(("sw", n)), label, on, look::accent()) {
            self.put(n, if on { 0.0 } else { 1.0 });
        }
    }
    /// The round On button at the left of an effect: red when active.
    fn on_button(&mut self, ui: &mut egui::Ui, r: Rect, n: &str) {
        if !self.has(n) {
            return;
        }
        let on = self.on(n);
        let resp = ui.interact(r, self.id.with(("on", n)), Sense::click()).on_hover_text("On / Off");
        let p = ui.painter();
        p.rect_filled(r, 4.0, look::group_bg());
        p.circle_filled(r.center(), 4.5, if on { Color32::from_rgb(0xe8, 0x3a, 0x30) } else { Color32::from_gray(0x55) });
        p.text(pos2(r.max.x + 3.0, r.center().y), Align2::LEFT_CENTER, "", look::regular(10.0), look::text_dim());
        if resp.clicked() {
            self.put(n, if on { 0.0 } else { 1.0 });
        }
    }
    /// A pop-up menu with a small label above it.
    fn menu(&mut self, ui: &mut egui::Ui, r: Rect, n: &str, label: &str) {
        let Some((p, _)) = self.prm(n).map(|(p, v)| (p.clone(), v)) else { return };
        let cur = self.get(n).round().max(0.0) as usize;
        popup(ui, r, self.id.with(("menu", n)), label, cur, p.choices, |k| self.put_idx(n, k));
    }
    /// A clickable word that opens the pop-up of a menu parameter; the choice is shown beside it.
    fn label_menu(&mut self, ui: &mut egui::Ui, r: Rect, n: &str, word: &str) {
        let Some((p, _)) = self.prm(n).map(|(p, v)| (p.clone(), v)) else { return };
        let cur = self.get(n).round().max(0.0) as usize;
        let resp = ui.interact(r, self.id.with(("lbl", n)), Sense::click());
        let pt = ui.painter();
        pt.text(pos2(r.min.x, r.center().y), Align2::LEFT_CENTER, word, look::bold(12.0), if resp.hovered() { look::accent() } else { look::text() });
        pt.text(pos2(r.min.x + 62.0, r.center().y), Align2::LEFT_CENTER, p.choices.get(cur).copied().unwrap_or(""), look::regular(11.0), look::text_dim());
        let mut picked = None;
        egui::Popup::menu(&resp).show_fit(|ui| {
            for (i, c) in p.choices.iter().enumerate() {
                if ui.add(egui::Button::selectable(i == cur, *c)).clicked() {
                    picked = Some(i);
                    ui.close();
                }
            }
        });
        if let Some(k) = picked {
            self.put_idx(n, k);
        }
    }
    /// The EQ / CUSTOM EQ label over the tone knobs: click it to choose the EQ type.
    fn eq_label(&mut self, ui: &mut egui::Ui, r: Rect) {
        let Some((p, _)) = self.prm("EQ Model").map(|(p, v)| (p.clone(), v)) else { return };
        let cur = self.get("EQ Model").round().max(0.0) as usize;
        let word = if p.choices.get(cur).is_some_and(|c| c.to_lowercase().contains("custom")) { "CUSTOM EQ" } else { "EQ" };
        let resp = ui.interact(r, self.id.with("eqlbl"), Sense::click());
        ui.painter().text(r.center(), Align2::CENTER_CENTER, word, look::bold(11.0), if resp.hovered() { look::accent() } else { look::text_dim() });
        let mut picked = None;
        egui::Popup::menu(&resp).show_fit(|ui| {
            for (i, c) in p.choices.iter().enumerate() {
                if ui.add(egui::Button::selectable(i == cur, *c)).clicked() {
                    picked = Some(i);
                    ui.close();
                }
            }
        });
        if let Some(k) = picked {
            self.put_idx("EQ Model", k);
        }
    }
    fn put_idx(&mut self, n: &str, k: usize) {
        self.put(n, k as f32);
    }
    fn slider(&mut self, ui: &mut egui::Ui, r: Rect, n: &str) {
        let Some((p, _)) = self.prm(n).map(|(p, v)| (p.clone(), v)) else { return };
        let mut v = self.get(n);
        if hslider(ui, r, self.id.with(("sl", n)), &mut v, p.min, p.max, p.default) {
            self.put(n, v);
        }
    }
    /// The Output: a slider with its value in the full interface, a field in the small one.
    fn output(&mut self, ui: &mut egui::Ui, at: Pos2, n: &str, full: bool) {
        let Some((p, _)) = self.prm(n).map(|(p, v)| (p.clone(), v)) else { return };
        ui.painter().text(pos2(at.x, at.y + 11.0), Align2::LEFT_CENTER, "Output", look::regular(11.0), look::text_dim());
        let mut v = self.get(n);
        if full {
            let r = Rect::from_min_size(at + vec2(46.0, 0.0), vec2(120.0, 22.0));
            if hslider(ui, r, self.id.with(("out", n)), &mut v, p.min, p.max, p.default) {
                self.put(n, v);
            }
        } else {
            let r = Rect::from_min_size(at + vec2(46.0, 0.0), vec2(74.0, 22.0));
            ui.painter().rect_filled(r, 4.0, look::lcd_bg());
            ui.painter().text(r.center(), Align2::CENTER_CENTER, shown(&p, v), look::regular(12.0), look::lcd_text());
            if crate::widgets::value_slot(ui, r, self.id.with(("outf", n)), &mut v, p.min, p.max, p.default, 0.1, &|x| shown(&p, x)) {
                self.put(n, v);
            }
        }
    }
}

fn capsule(ui: &mut egui::Ui, r: Rect, id: egui::Id, label: &str, on: bool, col: Color32) -> bool {
    let resp = ui.interact(r, id, Sense::click());
    let p = ui.painter();
    p.rect_filled(r, 5.0, if on { col } else if resp.hovered() { look::button_on() } else { look::group_bg() });
    p.text(r.center(), Align2::CENTER_CENTER, label, look::regular(11.0), if on { Color32::WHITE } else { look::text() });
    resp.clicked()
}

/// A pop-up slot: label above, the choice in a rounded field.
fn popup(ui: &mut egui::Ui, r: Rect, id: egui::Id, label: &str, cur: usize, choices: &[&str], mut pick: impl FnMut(usize)) {
    ui.painter().text(pos2(r.min.x + 2.0, r.min.y - 7.0), Align2::LEFT_CENTER, label, look::regular(10.0), look::text_dim());
    ui.painter().rect_filled(r, 5.0, look::lcd_bg());
    if let Some(k) = crate::widgets::choice_slot(ui, r, id, cur, choices) {
        pick(k);
    }
}

fn hslider(ui: &mut egui::Ui, r: Rect, id: egui::Id, v: &mut f32, lo: f32, hi: f32, def: f32) -> bool {
    let resp = ui.interact(r, id, Sense::click_and_drag());
    let mut changed = false;
    if resp.dragged() {
        let f = (*v - lo) / (hi - lo).max(1e-6);
        *v = lo + crate::gesture::slider_drag(f, resp.drag_delta().x, r.width() - 12.0) * (hi - lo);
        changed = true;
    } else if crate::gesture::command_click(ui, &resp)
        && let Some(pt) = resp.interact_pointer_pos()
    {
        *v = lo + crate::gesture::slider_at(pt.x, r.min.x + 6.0, r.width() - 12.0) * (hi - lo);
        changed = true;
    }
    if resp.double_clicked() {
        *v = def;
        changed = true;
    }
    if crate::finescroll::apply(ui, &resp, v, lo, hi) {
        changed = true;
    }
    let f = ((*v - lo) / (hi - lo).max(1e-6)).clamp(0.0, 1.0);
    let p = ui.painter();
    let y = r.center().y;
    p.line_segment([pos2(r.min.x + 6.0, y), pos2(r.max.x - 6.0, y)], Stroke::new(3.0, look::lcd_bg()));
    let x = r.min.x + 6.0 + f * (r.width() - 12.0);
    p.line_segment([pos2(r.min.x + 6.0, y), pos2(x, y)], Stroke::new(3.0, look::accent()));
    p.circle_filled(pos2(x, y), 6.0, if resp.hovered() || resp.dragged() { Color32::WHITE } else { Color32::from_gray(0xd0) });
    changed
}

fn vslider(ui: &mut egui::Ui, r: Rect, id: egui::Id, v: &mut f32, lo: f32, hi: f32, def: f32, label: &str) -> bool {
    let resp = ui.interact(r, id, Sense::click_and_drag()).on_hover_text(format!("{label}: {v:+.1} dB"));
    let track = Rect::from_min_max(pos2(r.min.x, r.min.y), pos2(r.max.x, r.max.y - 14.0));
    let mut changed = false;
    if resp.dragged() {
        let f = (*v - lo) / (hi - lo).max(1e-6);
        *v = lo + crate::gesture::slider_drag(f, -resp.drag_delta().y, track.height() - 10.0) * (hi - lo);
        changed = true;
    } else if crate::gesture::command_click(ui, &resp)
        && let Some(pt) = resp.interact_pointer_pos()
    {
        *v = hi - crate::gesture::slider_at(pt.y, track.min.y + 5.0, track.height() - 10.0) * (hi - lo);
        changed = true;
    }
    if resp.double_clicked() {
        *v = def;
        changed = true;
    }
    if crate::finescroll::apply(ui, &resp, v, lo, hi) {
        changed = true;
    }
    let f = ((*v - lo) / (hi - lo).max(1e-6)).clamp(0.0, 1.0);
    let p = ui.painter();
    let x = track.center().x;
    p.line_segment([pos2(x, track.min.y + 5.0), pos2(x, track.max.y - 5.0)], Stroke::new(3.0, look::lcd_bg()));
    let y = track.max.y - 5.0 - f * (track.height() - 10.0);
    p.circle_filled(pos2(x, y), 5.0, Color32::from_gray(0xd0));
    p.text(pos2(x, r.max.y - 6.0), Align2::CENTER_CENTER, label, look::regular(9.0), look::text_dim());
    changed
}

/// The display of the chosen cabinet: its speakers (their number and size), the grille cloth
/// and, when `mic` is given, the microphone over the first speaker (x: 0 centre to 1 rim).
pub fn cabinet_graphic(p: &egui::Painter, r: Rect, speaker: &str, mic: Option<(f32, f32)>) {
    p.rect_filled(r, 6.0, look::lcd_bg());
    let (n, inches) = speakers_of(speaker);
    let name_col = look::text_dim();
    p.text(pos2(r.max.x - 8.0, r.min.y + 10.0), Align2::RIGHT_CENTER, speaker, look::regular(11.0), name_col);
    if n == 0 {
        p.text(r.center(), Align2::CENTER_CENTER, "Direct", look::regular(14.0), name_col);
        return;
    }
    let (cols, rows) = speaker_grid(n);
    let cab = r.shrink2(vec2(r.width() * 0.2, 14.0));
    let cab = Rect::from_center_size(cab.center(), vec2(cab.width().min(cab.height() * 1.7 * (cols as f32 / rows as f32).max(0.8)), cab.height()));
    p.rect_filled(cab, 4.0, Color32::from_rgb(0x4a, 0x38, 0x28));
    p.rect_stroke(cab, 4.0, Stroke::new(1.5, Color32::from_rgb(0x2a, 0x20, 0x18)), egui::StrokeKind::Inside);
    let cell = vec2(cab.width() / cols as f32, cab.height() / rows as f32);
    let rad = cell.min_elem() * 0.5 * (0.55 + 0.4 * (inches / 15.0).clamp(0.3, 1.0));
    for k in 0..n {
        let (cx, cy) = (k % cols, k / cols);
        let c = cab.min + vec2(cell.x * (cx as f32 + 0.5), cell.y * (cy as f32 + 0.5));
        p.circle_filled(c, rad, Color32::from_gray(0x22));
        p.circle_stroke(c, rad, Stroke::new(1.5, Color32::from_gray(0x70)));
        p.circle_filled(c, rad * 0.35, Color32::from_gray(0x38));
        if k == 0
            && let Some((x, _)) = mic
        {
            p.circle_filled(c + vec2(x.clamp(0.0, 1.0) * rad * 0.9, 0.0), 4.0, Color32::WHITE);
        }
    }
}

/// The mic's XY pad: shown above the Mic pop-up while the pointer is over it (or being
/// dragged); the white dot is the mic (horizontal: position, centre to rim; vertical:
/// distance, close at the bottom). Returns the new (x, z) when dragged.
fn mic_pad(ui: &mut egui::Ui, id: egui::Id, menu: Rect, x: f32, z: f32) -> Option<(f32, f32)> {
    let pad = Rect::from_min_size(pos2(menu.max.x - 160.0, menu.min.y - 126.0), vec2(160.0, 118.0));
    let drag_id = id.with("dragging");
    let dragging: bool = ui.data(|d| d.get_temp(drag_id)).unwrap_or(false);
    let over = ui.ctx().pointer_hover_pos().is_some_and(|q| pad.contains(q) || menu.expand(2.0).contains(q));
    if !(over || dragging) {
        return None;
    }
    let p = ui.painter().clone();
    p.rect_filled(pad, 6.0, look::lcd_bg().gamma_multiply(0.96));
    p.rect_stroke(pad, 6.0, Stroke::new(1.0, look::line()), egui::StrokeKind::Inside);
    // the speaker's cone at the bottom left, its rings
    let cone = pos2(pad.min.x + 8.0, pad.max.y - 8.0);
    for k in 1..=4 {
        p.circle_stroke(cone, k as f32 * (pad.width() - 16.0) / 4.0, Stroke::new(1.0, Color32::from_gray(0x3a)));
    }
    let pad_in = pad.shrink(8.0);
    let resp = ui.interact(pad, id.with("pad"), Sense::drag());
    let mut out = None;
    if resp.dragged()
        && let Some(pt) = resp.interact_pointer_pos()
    {
        let nx = ((pt.x - pad_in.min.x) / pad_in.width()).clamp(0.0, 1.0);
        let nz = ((pad_in.max.y - pt.y) / pad_in.height()).clamp(0.0, 1.0);
        out = Some((nx, nz));
    }
    ui.data_mut(|d| d.insert_temp(drag_id, resp.dragged()));
    let (x, z) = out.unwrap_or((x, z));
    let dot = pos2(pad_in.min.x + x * pad_in.width(), pad_in.max.y - z * pad_in.height());
    p.circle_filled(dot, 6.0, Color32::WHITE);
    p.text(pos2(pad.min.x + 6.0, pad.min.y + 8.0), Align2::LEFT_CENTER, "Position / Distance", look::regular(9.0), look::text_dim());
    out
}

/// The window.
pub fn view(ui: &mut egui::Ui, name: &str, params: &[Param], values: &[f32], set: &mut Set) {
    let id = ui.scope_id().with(("amp-view", name));
    let mut a = A { params, values, set, id };
    match name {
        "Amp Designer" => amp_designer(ui, &mut a),
        "Bass Amp Designer" => bass_amp(ui, &mut a),
        _ => guitar_amp_pro(ui, &mut a),
    }
}

/// The disclosure arrow right of Output: full or small interface.
fn disclosure(ui: &mut egui::Ui, id: egui::Id, at: Pos2, full: &mut bool) {
    let r = Rect::from_center_size(at, vec2(20.0, 20.0));
    let resp = ui.interact(r, id, Sense::click()).on_hover_text(if *full { "Small interface" } else { "Full interface" });
    let c = if resp.hovered() { look::text() } else { look::text_dim() };
    let (a, b) = (at, 4.5);
    let pts = if *full { vec![a + vec2(-b, -b * 0.6), a + vec2(b, -b * 0.6), a + vec2(0.0, b * 0.8)] } else { vec![a + vec2(-b * 0.6, -b), a + vec2(-b * 0.6, b), a + vec2(b * 0.8, 0.0)] };
    ui.painter().add(egui::Shape::convex_polygon(pts, c, Stroke::NONE));
    if resp.clicked() {
        *full = !*full;
    }
}

fn amp_designer(ui: &mut egui::Ui, a: &mut A) {
    let w = ui.available_width().max(700.0);
    let (area, _) = ui.allocate_exact_size(vec2(w, 400.0), Sense::hover());
    let o = area.min;
    let full_id = a.id.with("full");
    let mut full: bool = ui.data(|d| d.get_temp(full_id)).unwrap_or(true);
    let speaker = a.prm("Speaker").map(|(p, _)| p.choices).and_then(|c| c.get(a.get("Speaker").round().max(0.0) as usize).copied()).unwrap_or("");
    let mic = full.then(|| (a.get("Mic Position X"), a.get("Mic Position Z")));
    cabinet_graphic(ui.painter(), Rect::from_min_size(o + vec2(8.0, 0.0), vec2(w - 16.0, 110.0)), speaker, mic);
    // the knob row: Gain at the left end; Bass, Mids, Treble; the effects in the centre;
    // Presence and Master at the right end
    let ky = o.y + 124.0;
    let kx = o.x + 8.0;
    for (i, (n, l)) in [("Gain", "Gain"), ("Bass", "Bass"), ("Mids", "Mids"), ("Treble", "Treble")].iter().enumerate() {
        a.knob(ui, pos2(kx + 66.0 * i as f32, ky + 48.0), n, l);
    }
    // the label above Bass / Mids / Treble: EQ, or CUSTOM EQ; clicking it chooses the EQ type
    a.eq_label(ui, Rect::from_min_size(pos2(kx + 66.0, ky + 26.0), vec2(198.0, 18.0)));
    a.knob(ui, pos2(o.x + w - 8.0 - 132.0, ky + 48.0), "Presence", "Presence");
    a.knob(ui, pos2(o.x + w - 8.0 - 66.0, ky + 48.0), "Master", "Master");
    let cx0 = kx + 4.0 * 66.0 + 16.0;
    let cw = (o.x + w - 8.0 - 132.0 - 16.0) - cx0;
    // the effects: the Tremolo / Vibrato and the Reverb, each with its On button
    a.on_button(ui, Rect::from_min_size(pos2(cx0, ky + 4.0), vec2(22.0, 20.0)), "FX Enable");
    a.menu(ui, Rect::from_min_size(pos2(cx0 + 28.0, ky + 4.0), vec2(92.0, 20.0)), "FX Type", "");
    a.switch(ui, Rect::from_min_size(pos2(cx0 + 126.0, ky + 4.0), vec2(48.0, 20.0)), "FX Sync", "Sync");
    a.on_button(ui, Rect::from_min_size(pos2(cx0, ky + 28.0), vec2(22.0, 20.0)), "Reverb Enable");
    // the word REVERB opens the reverb type menu; the chosen type is shown beside it
    a.label_menu(ui, Rect::from_min_size(pos2(cx0 + 28.0, ky + 28.0), vec2(146.0, 20.0)), "Reverb Type", "REVERB");
    let kc = cx0 + (cw - 198.0).max(0.0) / 2.0;
    a.knob(ui, pos2(kc, ky + 48.0), "FX Speed", "Speed");
    a.knob(ui, pos2(kc + 66.0, ky + 48.0), "FX Depth", "Depth");
    a.knob(ui, pos2(kc + 132.0, ky + 48.0), "Reverb Level", "Reverb");
    // the pop-ups at the bottom; the Mic pop-up and the Output at the lower right
    let by = o.y + 300.0;
    let model_i = a.get("Model").round().max(0.0) as usize;
    let models = a.prm("Model").map(|(p, _)| p.choices).unwrap_or(&[]);
    let mut picked = None;
    popup(ui, Rect::from_min_size(pos2(kx, by), vec2(150.0, 22.0)), a.id.with("model"), "Model", model_i, models, |k| picked = Some(k));
    if let Some(k) = picked {
        a.put("Model", k as f32);
    }
    a.menu(ui, Rect::from_min_size(pos2(kx + 160.0, by), vec2(140.0, 22.0)), "Amp", "Amp");
    a.menu(ui, Rect::from_min_size(pos2(kx + 430.0, by), vec2(150.0, 22.0)), "Speaker", "Cabinet");
    let right = o.x + w - 8.0;
    let mic_menu = Rect::from_min_size(pos2(right - 150.0, by), vec2(150.0, 22.0));
    if full {
        a.menu(ui, mic_menu, "Microphone Type", "Mic");
    }
    a.output(ui, pos2(right - 196.0, by + 38.0), "Output Level", full);
    disclosure(ui, a.id.with("disc"), pos2(right - 10.0, by + 49.0), &mut full);
    if full && let Some((x, z)) = mic_pad(ui, a.id.with("micpad"), mic_menu, a.get("Mic Position X"), a.get("Mic Position Z")) {
        a.put("Mic Position X", x);
        a.put("Mic Position Z", z);
    }
    ui.data_mut(|d| d.insert_temp(full_id, full));
}

fn bass_amp(ui: &mut egui::Ui, a: &mut A) {
    let w = ui.available_width().max(700.0);
    let (area, _) = ui.allocate_exact_size(vec2(w, 500.0), Sense::hover());
    let o = area.min;
    let kx = o.x + 8.0;
    let right = o.x + w - 8.0;
    let full_id = a.id.with("full");
    let di_id = a.id.with("di");
    let mut full: bool = ui.data(|d| d.get_temp(full_id)).unwrap_or(true);
    let mut di: bool = ui.data(|d| d.get_temp(di_id)).unwrap_or(false);
    // the Amp / Direct Box buttons
    if capsule(ui, Rect::from_min_size(pos2(kx, o.y), vec2(70.0, 22.0)), a.id.with("b-amp"), "Amp", !di, look::accent()) {
        di = false;
    }
    if capsule(ui, Rect::from_min_size(pos2(kx + 76.0, o.y), vec2(100.0, 22.0)), a.id.with("b-di"), "Direct Box", di, look::accent()) {
        di = true;
    }
    let speaker = a.prm("Speaker").map(|(p, _)| p.choices).and_then(|c| c.get(a.get("Speaker").round().max(0.0) as usize).copied()).unwrap_or("");
    let mic = full.then(|| (a.get("Mic Position X"), a.get("Mic Position Z")));
    cabinet_graphic(ui.painter(), Rect::from_min_size(o + vec2(8.0, 28.0), vec2(w - 16.0, 100.0)), speaker, mic);
    let ky = o.y + 140.0;
    if di {
        // the Direct Box: Boost, HF Cut, Tone
        ui.painter().text(pos2(kx, ky + 8.0), Align2::LEFT_CENTER, "Direct Box", look::bold(13.0), look::text());
        a.knob(ui, pos2(kx + 40.0, ky + 120.0), "D.I. Boost", "Boost");
        a.switch(ui, Rect::from_min_size(pos2(kx + 150.0, ky + 130.0), vec2(80.0, 24.0)), "D.I. HF Cut", "HF Cut");
        a.switch(ui, Rect::from_min_size(pos2(kx + 240.0, ky + 130.0), vec2(60.0, 24.0)), "D.I. Tone On", "Tone");
        a.menu(ui, Rect::from_min_size(pos2(kx + 308.0, ky + 130.0), vec2(60.0, 24.0)), "D.I. Tone", "");
    } else {
        // Gain at the left end, Bass / Mids / Treble, the additional EQ over the compressor in
        // the centre, Master (with the EQ switch above it) at the far right
        let kr = ky + 118.0;
        a.knob(ui, pos2(kx, kr), "Gain", "Gain");
        a.menu(ui, Rect::from_min_size(pos2(kx, ky + 40.0), vec2(60.0, 20.0)), "Channel", "Channel");
        a.switch(ui, Rect::from_min_size(pos2(kx, ky + 78.0), vec2(60.0, 20.0)), "Bright", "Bright");
        for (i, (n, l)) in [("Bass", "Bass"), ("Mids", "Mids"), ("Treble", "Treble")].iter().enumerate() {
            a.knob(ui, pos2(kx + 70.0 + 66.0 * i as f32, kr), n, l);
        }
        for (i, n) in ["Low", "1-2-3", "High"].iter().enumerate() {
            a.menu(ui, Rect::from_min_size(pos2(kx + 74.0 + 66.0 * i as f32, kr - 24.0), vec2(56.0, 18.0)), n, "");
        }
        // Presence and Master at the right end
        a.knob(ui, pos2(right - 132.0, kr), "Presence", "Presence");
        a.knob(ui, pos2(right - 66.0, kr), "Master", "Master");
        a.switch(ui, Rect::from_min_size(pos2(right - 62.0, kr - 34.0), vec2(58.0, 22.0)), "EQ", "EQ");
        let cx0 = kx + 70.0 + 3.0 * 66.0 + 14.0;
        let cw = right - 132.0 - 14.0 - cx0;
        // the additional EQ, above the compressor controls
        if a.on("EQ") {
            let er = Rect::from_min_size(pos2(cx0, ky), vec2(cw, 112.0));
            ui.painter().rect_filled(er, 6.0, look::lcd_bg());
            a.menu(ui, Rect::from_min_size(pos2(er.min.x + 6.0, er.min.y + 6.0), vec2(96.0, 18.0)), "Graph/Par EQ", "");
            a.menu(ui, Rect::from_min_size(pos2(er.max.x - 70.0, er.min.y + 6.0), vec2(64.0, 18.0)), "EQ Position", "");
            if a.get("Graph/Par EQ").round() < 0.5 {
                let n = ["40 Hz", "100 Hz", "250 Hz", "625 Hz", "1560 Hz", "3900 Hz", "6600 Hz"];
                let sw = (er.width() - 12.0) / 7.0;
                for (i, nm) in n.iter().enumerate() {
                    let sr = Rect::from_min_size(pos2(er.min.x + 6.0 + sw * i as f32, er.min.y + 28.0), vec2(sw, 80.0));
                    let Some((p, _)) = a.prm(nm).map(|(p, v)| (p.clone(), v)) else { continue };
                    let mut v = a.get(nm);
                    if vslider(ui, sr, a.id.with(("geq", i)), &mut v, p.min, p.max, p.default, nm.trim_end_matches(" Hz")) {
                        a.put(nm, v);
                    }
                }
            } else {
                for (i, (n, l)) in [("LMF Gain", "LMF Gain"), ("LMF Freq", "LMF Freq"), ("LMF Q", "LMF Q"), ("HMF Gain", "HMF Gain"), ("HMF Freq", "HMF Freq"), ("HMF Q", "HMF Q")].iter().enumerate() {
                    a.knob(ui, pos2(er.min.x + (er.width() - 6.0 * 54.0) / 2.0 + 54.0 * i as f32 - 6.0, er.min.y + 26.0), n, l);
                }
            }
        }
        // the compressor controls
        let cy = kr;
        a.switch(ui, Rect::from_min_size(pos2(cx0 + 4.0, cy - 30.0), vec2(86.0, 22.0)), "Compressor", "Compressor");
        a.menu(ui, Rect::from_min_size(pos2(cx0 + 98.0, cy - 30.0), vec2(70.0, 22.0)), "Compressor Mode", "");
        let kc = cx0 + (cw - 198.0).max(0.0) / 2.0;
        a.knob(ui, pos2(kc, cy), "Comp", "Comp");
        a.knob(ui, pos2(kc + 66.0, cy), "Compressor Threshold", "Threshold");
        a.knob(ui, pos2(kc + 132.0, cy), "Compressor Gain", "Gain");
    }
    // the bottom: the Model pop-up at the lower left, Amp and Cabinet, the Mic at the lower
    // right, and under them the blend slider and the Output
    let by = o.y + 380.0;
    let amp = a.get("Amp").round().max(0.0) as usize;
    let cab = a.get("Speaker").round().max(0.0) as usize;
    let mc = a.get("Microphone Type").round().max(0.0) as usize;
    let cur = BASS_MODELS.iter().position(|m| m.1 == amp && m.2 == cab && m.3 == mc).unwrap_or(BASS_MODELS.len());
    let mut names: Vec<&str> = BASS_MODELS.iter().map(|m| m.0).collect();
    names.push("Customized");
    let mut picked = None;
    popup(ui, Rect::from_min_size(pos2(kx, by), vec2(250.0, 22.0)), a.id.with("model"), "Model", cur, &names, |k| picked = Some(k));
    if let Some(k) = picked.filter(|k| *k < BASS_MODELS.len()) {
        let m = BASS_MODELS[k];
        a.put("Amp", m.1 as f32);
        a.put("Speaker", m.2 as f32);
        a.put("Microphone Type", m.3 as f32);
        if m.4 {
            a.put("Compressor", 1.0);
            a.put("EQ", 1.0);
        }
    }
    a.menu(ui, Rect::from_min_size(pos2(kx + 260.0, by), vec2(120.0, 22.0)), "Amp", "Amp");
    a.menu(ui, Rect::from_min_size(pos2(kx + 390.0, by), vec2(140.0, 22.0)), "Speaker", "Cabinet");
    let mic_menu = Rect::from_min_size(pos2(right - 150.0, by), vec2(150.0, 22.0));
    if full {
        a.menu(ui, mic_menu, "Microphone Type", "Mic");
    }
    // the blend controls at the bottom
    ui.painter().text(pos2(kx, by + 49.0), Align2::LEFT_CENTER, "Amp", look::regular(11.0), look::text_dim());
    a.slider(ui, Rect::from_min_size(pos2(kx + 34.0, by + 38.0), vec2(300.0, 22.0)), "Amp/DI Mix");
    ui.painter().text(pos2(kx + 342.0, by + 49.0), Align2::LEFT_CENTER, "D.I.", look::regular(11.0), look::text_dim());
    a.output(ui, pos2(right - 196.0, by + 38.0), "Output Gain", full);
    disclosure(ui, a.id.with("disc"), pos2(right - 10.0, by + 49.0), &mut full);
    if full && let Some((x, z)) = mic_pad(ui, a.id.with("micpad"), mic_menu, a.get("Mic Position X"), a.get("Mic Position Z")) {
        a.put("Mic Position X", x);
        a.put("Mic Position Z", z);
    }
    ui.data_mut(|d| {
        d.insert_temp(full_id, full);
        d.insert_temp(di_id, di);
    });
}

fn guitar_amp_pro(ui: &mut egui::Ui, a: &mut A) {
    let w = ui.available_width().max(640.0);
    let (area, _) = ui.allocate_exact_size(vec2(w, 520.0), Sense::hover());
    let o = area.min;
    let cx = o.x + w / 2.0;
    // the Amp, EQ and Speaker pop-ups at the top centre; the link buttons between them
    let ty = o.y + 14.0;
    a.menu(ui, Rect::from_center_size(pos2(cx - 190.0, ty + 11.0), vec2(150.0, 22.0)), "Amp", "Amp");
    a.switch(ui, Rect::from_center_size(pos2(cx - 90.0, ty + 11.0), vec2(40.0, 22.0)), "Amp-EQ Link", "Link");
    a.menu(ui, Rect::from_center_size(pos2(cx, ty + 11.0), vec2(90.0, 22.0)), "EQ", "EQ");
    a.switch(ui, Rect::from_center_size(pos2(cx + 70.0, ty + 11.0), vec2(40.0, 22.0)), "Amp-Speaker Link", "Link");
    a.menu(ui, Rect::from_center_size(pos2(cx + 190.0, ty + 11.0), vec2(160.0, 22.0)), "Speaker", "Speaker");
    // the speaker display near the top, with the microphone's position
    let speaker = a.prm("Speaker").map(|(p, _)| p.choices).and_then(|c| c.get(a.get("Speaker").round().max(0.0) as usize).copied()).unwrap_or("");
    let off = a.get("Mic Position").round() >= 1.0;
    cabinet_graphic(ui.painter(), Rect::from_min_size(o + vec2(8.0, 40.0), vec2(w - 16.0, 90.0)), speaker, Some((if off { 0.6 } else { 0.0 }, 0.0)));
    // the six knobs left to right, in a V
    let ky = o.y + 146.0;
    let span = w - 16.0;
    let names = ["Gain", "Bass", "Mids", "Treble", "Presence", "Master"];
    for (i, n) in names.iter().enumerate() {
        let x = o.x + 8.0 + span * (i as f32 + 0.5) / 6.0 - 33.0;
        let dip = 14.0 * (1.0 - (2.0 * i as f32 - 5.0).abs() / 5.0);
        a.knob(ui, pos2(x, ky + dip), n, n);
    }
    // the Effects: each with its On button (red when active) at its left
    let ey = ky + 112.0;
    ui.painter().text(pos2(o.x + 12.0, ey), Align2::LEFT_CENTER, "Effects", look::bold(12.0), look::text());
    a.on_button(ui, Rect::from_min_size(pos2(o.x + 12.0, ey + 14.0), vec2(22.0, 22.0)), "FX");
    a.menu(ui, Rect::from_min_size(pos2(o.x + 40.0, ey + 14.0), vec2(90.0, 22.0)), "FX Type", "");
    a.knob(ui, pos2(o.x + 140.0, ey + 6.0), "Depth", "Depth");
    a.knob(ui, pos2(o.x + 206.0, ey + 6.0), "Speed", "Speed");
    a.switch(ui, Rect::from_min_size(pos2(o.x + 280.0, ey + 14.0), vec2(48.0, 22.0)), "Sync", "Sync");
    if a.on("Sync") {
        a.menu(ui, Rect::from_min_size(pos2(o.x + 334.0, ey + 14.0), vec2(80.0, 22.0)), "Sync Speed", "");
    }
    let rx = o.x + w * 0.5 + 40.0;
    a.on_button(ui, Rect::from_min_size(pos2(rx, ey + 14.0), vec2(22.0, 22.0)), "Reverb");
    a.menu(ui, Rect::from_min_size(pos2(rx + 28.0, ey + 14.0), vec2(90.0, 22.0)), "Reverb Type", "");
    a.knob(ui, pos2(rx + 130.0, ey + 6.0), "Reverb Level", "Level");
    // the Microphone Position (left) and Type (right)
    let my = ey + 104.0;
    ui.painter().text(pos2(o.x + 12.0, my), Align2::LEFT_CENTER, "Microphone", look::bold(12.0), look::text());
    for (i, l) in ["Centered", "Off-Center"].iter().enumerate() {
        let r = Rect::from_min_size(pos2(o.x + 12.0 + 96.0 * i as f32, my + 14.0), vec2(90.0, 24.0));
        if capsule(ui, r, a.id.with(("mp", i)), l, a.get("Mic Position").round() as usize == i, look::accent()) {
            a.put("Mic Position", i as f32);
        }
    }
    for (i, l) in ["Condenser", "Dynamic"].iter().enumerate() {
        let r = Rect::from_min_size(pos2(o.x + w * 0.5 + 12.0 + 96.0 * i as f32, my + 14.0), vec2(90.0, 24.0));
        if capsule(ui, r, a.id.with(("mt", i)), l, a.get("Mic Type").round() as usize == i, look::accent()) {
            a.put("Mic Type", i as f32);
        }
    }
    // the Output slider at the bottom, below the Effects
    a.output(ui, pos2(o.x + w - 200.0, o.y + 492.0), "Output", true);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cabinet_names_give_their_speakers() {
        assert_eq!(speakers_of("Tweed 4x10"), (4, 10.0));
        assert_eq!(speakers_of("Classic 8x10\""), (8, 10.0));
        assert_eq!(speakers_of("Modern 15\""), (1, 15.0));
        assert_eq!(speakers_of("UK 4x12 closed slanted"), (4, 12.0));
        assert_eq!(speakers_of("DI Box").0, 0);
        assert_eq!(speakers_of("Direct (PreAmp Out)").0, 0);
        assert_eq!(speaker_grid(4), (2, 2));
        assert_eq!(speaker_grid(8), (4, 2));
    }

    #[test]
    fn bass_models_fit_the_menus() {
        let fx = lg_fx::by_logic_name("Bass Amp Designer", 48000.0).unwrap();
        let len = |n: &str| fx.params().iter().find(|p| p.name == n).unwrap().choices.len();
        for m in BASS_MODELS {
            assert!(m.1 < len("Amp") && m.2 < len("Speaker") && m.3 < len("Microphone Type"), "{}", m.0);
        }
        // every parameter the window places exists
        for n in ["Gain", "Bass", "Mids", "Treble", "Master", "EQ", "Compressor", "Comp", "Compressor Threshold", "Compressor Gain", "Amp/DI Mix", "Output Gain", "Mic Position X", "Mic Position Z", "D.I. Boost", "Channel", "Bright"] {
            assert!(fx.params().iter().any(|p| p.name == n), "{n}");
        }
    }

    #[test]
    fn amp_windows_find_their_params() {
        for (plug, names) in [
            ("Amp Designer", &["Gain", "Presence", "Master", "Output Level", "FX Enable", "Reverb Enable", "Model", "Mic Position X", "Microphone Type"][..]),
            ("Guitar Amp Pro", &["Amp-EQ Link", "Amp-Speaker Link", "Mic Position", "Mic Type", "Output", "FX", "Reverb"][..]),
        ] {
            let fx = lg_fx::by_logic_name(plug, 48000.0).unwrap();
            for n in names {
                assert!(fx.params().iter().any(|p| p.name == *n), "{plug}: {n}");
            }
        }
    }
}
