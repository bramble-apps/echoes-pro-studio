//! ChromaVerb's window: two views switched by the Main / Details buttons at the upper right.
//!
//! Main: the graphic display with the Damping EQ overlay (four dots: drag sideways for the
//! frequency, up and down for the ratio, Alt-Ctrl-drag up and down for the Q, Alt-click to reset),
//! the Visualization button (the reverb's live spectrum behind the curve), and the most used
//! parameters (room type, Attack, Size, Density, Distance, Decay, Predelay, Early/Late, Wet / Dry).
//! Details: the six-band Output EQ in the display (bands red, orange, green, blue, purple, pink;
//! drag a band's shaded area sideways for its frequency; band 1's dot up and down for its Q, the
//! dots of bands 2 to 5 for their gain; Alt-Ctrl-drag for the Q; Alt-click resets the band), the
//! fields below it, Width, Mono Maker, Quality and Modulation.
//!
//! No picture of Logic's ChromaVerb is in the research; the layout follows the guide.

use egui::{Align2, Color32, Pos2, Rect, Sense, Stroke, pos2, vec2};
use lg_dsp::{Param, Unit};
use lg_fx::chroma_verb::{VIZ, VIZ_BANDS, VIZ_NAMES, attack_builds_volume, viz_freq};
use lg_fx::util::Coefs;

use crate::fxviews::Live;
use crate::look;

type Set = Vec<(u32, f32)>;

const DISPLAY: Color32 = Color32::from_rgb(0x10, 0x12, 0x15);
const GRID: Color32 = Color32::from_rgb(0x2a, 0x2e, 0x35);
const TEXT: Color32 = Color32::from_rgb(0xd4, 0xd6, 0xda);
const DIM: Color32 = Color32::from_rgb(0x8a, 0x8e, 0x94);
const BLUE: Color32 = Color32::from_rgb(0x4a, 0xa8, 0xf0);
const OFF: Color32 = Color32::from_rgb(0x48, 0x57, 0x6a);
/// Output EQ band colours: red, orange, green, blue, purple, pink.
const BAND: [Color32; 6] = [
    Color32::from_rgb(0xe0, 0x4c, 0x46),
    Color32::from_rgb(0xf0, 0x92, 0x34),
    Color32::from_rgb(0x58, 0xc8, 0x62),
    Color32::from_rgb(0x44, 0x90, 0xf0),
    Color32::from_rgb(0xa0, 0x6c, 0xe0),
    Color32::from_rgb(0xf0, 0x6c, 0xb4),
];
const RATE: f32 = 48000.0;
const DAMP: u32 = 23;
const EQ_ON: u32 = 36;
const EQ: u32 = 37;
/// The display's height.
pub const DISP_H: f32 = 230.0;
/// The window's default size.
pub const SIZE: egui::Vec2 = vec2(780.0, 600.0);

fn get(params: &[Param], values: &[f32], set: &Set, id: u32) -> f32 {
    set.iter().rev().find(|x| x.0 == id).map_or_else(|| params.iter().position(|p| p.id == id).map_or(0.0, |i| values[i]), |x| x.1)
}

fn def(params: &[Param], id: u32) -> f32 {
    params.iter().find(|p| p.id == id).map_or(0.0, |p| p.default)
}

fn range(params: &[Param], id: u32) -> (f32, f32) {
    params.iter().find(|p| p.id == id).map_or((0.0, 1.0), |p| (p.min, p.max))
}

fn fmt_hz(f: f32) -> String {
    if f >= 1000.0 { format!("{:.2} kHz", f / 1000.0) } else if f < 100.0 { format!("{f:.1} Hz") } else { format!("{f:.0} Hz") }
}

/// Which view is showing (false: Main).
fn details_id(ui: &egui::Ui) -> egui::Id {
    ui.make_persistent_id("cv-details")
}

/// A flat capsule button; true when clicked.
fn button(ui: &mut egui::Ui, r: Rect, id: &str, text: &str, on: bool) -> bool {
    let resp = ui.interact(r, ui.id().with(id), Sense::click());
    let fill = if on { look::button_on() } else if resp.hovered() { look::group_bg().gamma_multiply(1.2) } else { look::group_bg() };
    ui.painter().rect_filled(r, r.height() / 2.0, fill);
    ui.painter().text(r.center(), Align2::CENTER_CENTER, text, look::regular(12.0), if on { look::text() } else { look::text_dim() });
    resp.clicked()
}

pub fn view(ui: &mut egui::Ui, params: &[Param], values: &[f32], live: &Live, set: &mut Set) {
    let w = ui.available_width().max(520.0);
    let (full, _) = ui.allocate_exact_size(vec2(w, 560.0), Sense::hover());
    let dkey = details_id(ui);
    let mut details = ui.data(|d| d.get_temp::<bool>(dkey)).unwrap_or(false);
    // header: Visualization at the left, Main / Details at the upper right
    let viz_on = get(params, values, set, VIZ) > 0.5;
    if button(ui, Rect::from_min_size(pos2(full.min.x + 12.0, full.min.y + 6.0), vec2(104.0, 22.0)), "viz", "Visualization", viz_on) {
        set.push((VIZ, if viz_on { 0.0 } else { 1.0 }));
    }
    if button(ui, Rect::from_min_size(pos2(full.max.x - 12.0 - 70.0, full.min.y + 6.0), vec2(70.0, 22.0)), "details", "Details", details) {
        details = true;
    }
    if button(ui, Rect::from_min_size(pos2(full.max.x - 12.0 - 70.0 - 6.0 - 70.0, full.min.y + 6.0), vec2(70.0, 22.0)), "main", "Main", !details) {
        details = false;
    }
    ui.data_mut(|d| d.insert_temp(dkey, details));
    let disp = Rect::from_min_size(pos2(full.min.x + 12.0, full.min.y + 36.0), vec2(w - 24.0, DISP_H));
    draw_display_base(ui, disp, live, viz_on && get(params, values, set, VIZ) > 0.5);
    let below = full.min.y + 36.0 + DISP_H + 18.0;
    if details {
        output_eq(ui, params, values, set, disp);
        details_controls(ui, params, values, set, full, below);
    } else {
        damping(ui, params, values, set, disp);
        main_controls(ui, params, values, set, full, below);
    }
}

// ---------------------------------------------------------------------------------------------
// The display

fn x_of(disp: Rect, f: f32) -> f32 {
    disp.min.x + disp.width() * (f.clamp(20.0, 20000.0) / 20.0).log10() / 3.0
}

fn draw_display_base(ui: &mut egui::Ui, disp: Rect, live: &Live, viz: bool) {
    let p = ui.painter();
    p.rect_filled(disp, 4.0, DISPLAY);
    for f in [30.0, 40.0, 50.0, 60.0, 80.0, 100.0, 200.0, 300.0, 400.0, 500.0, 600.0, 800.0, 1000.0, 2000.0, 3000.0, 4000.0, 5000.0, 6000.0, 8000.0, 10000.0] {
        let x = x_of(disp, f);
        p.line_segment([pos2(x, disp.min.y), pos2(x, disp.max.y)], Stroke::new(1.0, GRID.gamma_multiply(if matches!(f as u32, 100 | 1000 | 10000) { 1.0 } else { 0.5 })));
    }
    for (f, t) in [(100.0, "100"), (1000.0, "1k"), (10000.0, "10k")] {
        p.text(pos2(x_of(disp, f) + 3.0, disp.max.y - 3.0), Align2::LEFT_BOTTOM, t, look::regular(10.0), DIM);
    }
    p.line_segment([pos2(disp.min.x, disp.center().y), pos2(disp.max.x, disp.center().y)], Stroke::new(1.0, GRID));
    if viz {
        // the reverb's live spectrum: one bar per band, -90 dB at the bottom, -30 dB at the top
        for i in 0..VIZ_BANDS {
            let Some(db) = live.get(VIZ_NAMES[i]) else { continue };
            let fr = ((db + 90.0) / 60.0).clamp(0.0, 1.0);
            let (x0, x1) = (x_of(disp, viz_freq(i) / 1.155), x_of(disp, viz_freq(i) * 1.155));
            let bar = Rect::from_min_max(pos2(x0 + 1.0, disp.max.y - disp.height() * fr), pos2(x1 - 1.0, disp.max.y));
            p.rect_filled(bar, 1.5, BLUE.gamma_multiply(0.30));
        }
        if let Some(d) = live.get("in") {
            let fr = ((d + 90.0) / 60.0).clamp(0.0, 1.0);
            p.rect_filled(Rect::from_min_max(pos2(disp.min.x + 3.0, disp.max.y - 4.0 - (disp.height() - 8.0) * fr), pos2(disp.min.x + 7.0, disp.max.y - 4.0)), 1.0, Color32::from_rgb(0xe8, 0xc0, 0x30));
        }
    }
}

fn polyline(p: &egui::Painter, disp: Rect, y_of: &dyn Fn(f32) -> f32, col: Color32, w: f32) {
    let pts: Vec<Pos2> = (0..=200).map(|i| {
        let f = 20.0 * 1000f32.powf(i as f32 / 200.0);
        pos2(x_of(disp, f), y_of(f).clamp(disp.min.y, disp.max.y))
    }).collect();
    p.add(egui::Shape::line(pts, Stroke::new(w, col)));
}

/// One dot's interaction: the response, and what a drag moved (dx, dy in points).
fn dot(ui: &mut egui::Ui, c: Pos2, id: egui::Id, col: Color32, filled: bool) -> egui::Response {
    let resp = ui.interact(Rect::from_center_size(c, vec2(18.0, 18.0)), id, Sense::click_and_drag());
    let r = if resp.hovered() || resp.dragged() { 7.5 } else { 6.0 };
    ui.painter().circle_filled(c, r, if filled { col } else { DISPLAY });
    ui.painter().circle_stroke(c, r, Stroke::new(1.6, col));
    resp
}

// Damping EQ: ratio 0.1..4 on a log scale, 1 (= Decay Time) near the middle.
const R_LO: f32 = -3.4;
const R_SPAN: f32 = 5.5;

fn ratio_y(disp: Rect, r: f32) -> f32 {
    let t = (r.max(0.1).log2() - R_LO) / R_SPAN;
    disp.max.y - 8.0 - (disp.height() - 16.0) * t.clamp(0.0, 1.0)
}

fn damping_curve(freqs: [f32; 4], ratios: [f32; 4], qs: [f32; 4], f: f32) -> f32 {
    let g = |r: f32| 20.0 * r.max(0.1).log10();
    let m = [
        Coefs::low_shelf(RATE, freqs[0], qs[0].max(0.3), g(ratios[0])),
        Coefs::peak(RATE, freqs[1], qs[1].max(0.2), g(ratios[1])),
        Coefs::peak(RATE, freqs[2], qs[2].max(0.2), g(ratios[2])),
        Coefs::high_shelf(RATE, freqs[3], qs[3].max(0.3), g(ratios[3])),
    ];
    m.iter().map(|c| c.magnitude(RATE, f)).product()
}

fn damping(ui: &mut egui::Ui, params: &[Param], values: &[f32], set: &mut Set, disp: Rect) {
    let g = |set: &Set, id| get(params, values, set, id);
    let mods = ui.input(|i| i.modifiers);
    let (mut fs, mut rs, mut qs) = ([0.0; 4], [0.0; 4], [0.0; 4]);
    for b in 0..4u32 {
        fs[b as usize] = g(set, DAMP + 3 * b);
        rs[b as usize] = g(set, DAMP + 3 * b + 1);
        qs[b as usize] = g(set, DAMP + 3 * b + 2);
    }
    // the dots first (their edits are applied before the curve is drawn)
    let mut moved = false;
    let mut centres = [Pos2::ZERO; 4];
    for b in 0..4usize {
        let c = pos2(x_of(disp, fs[b]), ratio_y(disp, rs[b]));
        centres[b] = c;
    }
    let mut new = (fs, rs, qs);
    for b in 0..4usize {
        let id = ui.id().with(("cv-damp", b));
        let resp = dot(ui, centres[b], id, BLUE, true);
        let base = DAMP + 3 * b as u32;
        if resp.dragged() {
            let d = resp.drag_delta();
            if mods.alt && mods.command {
                new.2[b] = (new.2[b] * (-d.y * 0.012).exp()).clamp(0.1, 4.0);
            } else {
                new.0[b] = (new.0[b] * 10f32.powf(d.x / disp.width() * 3.0)).clamp(20.0, 20000.0);
                new.1[b] = (new.1[b].log2() - d.y / (disp.height() - 16.0) * R_SPAN).exp2().clamp(0.1, 4.0);
            }
            moved = true;
            egui::Tooltip::always_open(ui.ctx().clone(), ui.layer_id(), id.with("tip"), egui::PopupAnchor::Pointer).show(|ui| {
                ui.label(format!("{}  ratio {:.2}  Q {:.2}", fmt_hz(new.0[b]), new.1[b], new.2[b]));
            });
            set.push((base, new.0[b]));
            set.push((base + 1, new.1[b]));
            set.push((base + 2, new.2[b]));
        } else if resp.clicked() && mods.alt {
            for k in 0..3 {
                set.push((base + k, def(params, base + k)));
            }
            moved = true;
            for (arr, k) in [(&mut new.0, 0), (&mut new.1, 1), (&mut new.2, 2)] {
                arr[b] = def(params, base + k);
            }
        }
    }
    let _ = moved;
    let (fs, rs, qs) = new;
    let p = ui.painter();
    p.line_segment([pos2(disp.min.x, ratio_y(disp, 1.0)), pos2(disp.max.x, ratio_y(disp, 1.0))], Stroke::new(1.0, GRID.gamma_multiply(1.6)));
    p.text(pos2(disp.min.x + 4.0, ratio_y(disp, 1.0) - 2.0), Align2::LEFT_BOTTOM, "Damping ratio 1.0", look::regular(10.0), DIM);
    polyline(p, disp, &|f| ratio_y(disp, damping_curve(fs, rs, qs, f)), BLUE, 2.0);
    // the dots drawn above were placed before the edit; the curve follows now
    for b in 0..4usize {
        let c = pos2(x_of(disp, fs[b]), ratio_y(disp, rs[b]));
        p.text(c + vec2(0.0, -14.0), Align2::CENTER_BOTTOM, (b + 1).to_string(), look::regular(10.0), BLUE);
    }
}

// ---------------------------------------------------------------------------------------------
// Output EQ

/// A band's parameter ids: (on, freq, gain, q).
fn band_ids(k: usize) -> (u32, u32, Option<u32>, Option<u32>) {
    match k {
        0 => (EQ, EQ + 1, None, Some(EQ + 3)),
        5 => (EQ + 20, EQ + 21, None, None),
        _ => {
            let on = EQ + 4 * k as u32;
            (on, on + 1, Some(on + 2), Some(on + 3))
        }
    }
}

/// A band's area (Hz): peaks span their bandwidth, shelves and cuts reach the edge.
fn band_area(k: usize, f: f32, q: f32) -> (f32, f32) {
    let half = (1.0 / (2.0 * q.max(0.05))).asinh() / std::f32::consts::LN_2;
    match k {
        0 => (20.0, f),
        5 => (f, 20000.0),
        1 => (20.0, f * 2f32.powf(half.max(0.5))),
        4 => (f / 2f32.powf(half.max(0.5)), 20000.0),
        _ => (f / 2f32.powf(half), f * 2f32.powf(half)),
    }
}

fn gain_y(disp: Rect, db: f32) -> f32 {
    disp.center().y - db.clamp(-24.0, 24.0) / 24.0 * (disp.height() / 2.0 - 8.0)
}

fn q_y(disp: Rect, q: f32) -> f32 {
    disp.center().y - (q.max(0.1) / 0.71).log10() / 1.15 * (disp.height() / 2.0 - 8.0) * 0.9
}

/// The Output EQ's response in dB at `f`.
fn eq_db(params: &[Param], values: &[f32], set: &Set, f: f32) -> f32 {
    let g = |id| get(params, values, set, id);
    if g(EQ_ON) < 0.5 {
        return 0.0;
    }
    let on = |i: u32| g(EQ + i) > 0.5;
    let mut m = 1.0f32;
    if on(0) {
        let c = if g(EQ + 2) <= 1.5 { Coefs::hp1(RATE, g(EQ + 1)) } else { Coefs::highpass(RATE, g(EQ + 1), g(EQ + 3)) };
        m *= c.magnitude(RATE, f);
    }
    for (b, o) in [(0, 4u32), (1, 8), (2, 12), (3, 16)] {
        if on(o) {
            let (fr, ga, q) = (g(EQ + o + 1), g(EQ + o + 2), g(EQ + o + 3));
            let c = match b {
                0 => Coefs::low_shelf(RATE, fr, q, ga),
                3 => Coefs::high_shelf(RATE, fr, q, ga),
                _ => Coefs::peak(RATE, fr, q, ga),
            };
            m *= c.magnitude(RATE, f);
        }
    }
    if on(20) {
        let c = if g(EQ + 22) <= 1.5 { Coefs::lp1(RATE, g(EQ + 21)) } else { Coefs::lowpass(RATE, g(EQ + 21), 0.71) };
        m *= c.magnitude(RATE, f);
    }
    20.0 * m.max(1e-6).log10()
}

fn output_eq(ui: &mut egui::Ui, params: &[Param], values: &[f32], set: &mut Set, disp: Rect) {
    let mods = ui.input(|i| i.modifiers);
    let master = get(params, values, set, EQ_ON) > 0.5;
    // 0 dB line and the gain scale
    {
        let p = ui.painter();
        for db in [-18.0, -12.0, -6.0, 6.0, 12.0, 18.0] {
            let y = gain_y(disp, db);
            p.line_segment([pos2(disp.min.x, y), pos2(disp.max.x, y)], Stroke::new(1.0, GRID.gamma_multiply(0.5)));
            p.text(pos2(disp.max.x - 4.0, y - 1.0), Align2::RIGHT_BOTTOM, format!("{db:+.0}"), look::regular(9.0), DIM);
        }
    }
    // shaded areas and their drags
    for k in 0..6usize {
        let (on_id, f_id, g_id, q_id) = band_ids(k);
        let on = get(params, values, set, on_id) > 0.5 && master;
        let f = get(params, values, set, f_id);
        let q = q_id.map_or(0.71, |i| get(params, values, set, i));
        let (a, b) = band_area(k, f, q);
        let area = Rect::from_min_max(pos2(x_of(disp, a), disp.min.y), pos2(x_of(disp, b).max(x_of(disp, a) + 4.0), disp.max.y));
        let col = if on { BAND[k] } else { OFF };
        ui.painter().rect_filled(area, 0.0, col.gamma_multiply(if on { 0.14 } else { 0.05 }));
        if on {
            let resp = ui.interact(area, ui.id().with(("cv-area", k)), Sense::click_and_drag());
            if resp.dragged() && !(mods.alt && mods.command) {
                let nf = (f * 10f32.powf(resp.drag_delta().x / disp.width() * 3.0)).clamp(20.0, 20000.0);
                let (lo, hi) = range(params, f_id);
                set.push((f_id, nf.clamp(lo, hi)));
                ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
            } else if resp.dragged() {
                if let Some(qi) = q_id {
                    let (lo, hi) = range(params, qi);
                    set.push((qi, (q * (-resp.drag_delta().y * 0.012).exp()).clamp(lo, hi)));
                }
            }
            if resp.clicked() && mods.alt {
                reset_band(params, k, set);
            }
        }
        let _ = g_id;
    }
    // the curve
    let curve_pts: Vec<Pos2> = (0..=240).map(|i| {
        let f = 20.0 * 1000f32.powf(i as f32 / 240.0);
        pos2(x_of(disp, f), gain_y(disp, eq_db(params, values, set, f)))
    }).collect();
    ui.painter().add(egui::Shape::line(curve_pts, Stroke::new(2.0, if master { TEXT } else { OFF })));
    // the dots
    for k in 0..6usize {
        let (on_id, f_id, g_id, q_id) = band_ids(k);
        let on = get(params, values, set, on_id) > 0.5 && master;
        let f = get(params, values, set, f_id);
        let q = q_id.map_or(0.71, |i| get(params, values, set, i));
        let gdb = g_id.map_or(0.0, |i| get(params, values, set, i));
        let y = match k {
            0 => q_y(disp, q),
            5 => disp.center().y,
            _ => gain_y(disp, gdb),
        };
        let c = pos2(x_of(disp, f), y);
        let col = if on { BAND[k] } else { OFF };
        let id = ui.id().with(("cv-bdot", k));
        if !on {
            ui.painter().circle_stroke(c, 5.0, Stroke::new(1.4, col));
            continue;
        }
        let resp = dot(ui, c, id, col, true);
        if resp.dragged() {
            let d = resp.drag_delta();
            if mods.alt && mods.command {
                if let Some(qi) = q_id {
                    let (lo, hi) = range(params, qi);
                    set.push((qi, (q * (-d.y * 0.012).exp()).clamp(lo, hi)));
                }
            } else {
                let (lo, hi) = range(params, f_id);
                set.push((f_id, (f * 10f32.powf(d.x / disp.width() * 3.0)).clamp(lo, hi)));
                match (k, g_id, q_id) {
                    (0, _, Some(qi)) => {
                        let (lo, hi) = range(params, qi);
                        set.push((qi, (q * (-d.y * 0.012).exp()).clamp(lo, hi)));
                    }
                    (_, Some(gi), _) => {
                        let (lo, hi) = range(params, gi);
                        set.push((gi, (gdb - d.y / (disp.height() / 2.0 - 8.0) * 24.0).clamp(lo, hi)));
                    }
                    _ => {}
                }
            }
            egui::Tooltip::always_open(ui.ctx().clone(), ui.layer_id(), id.with("tip"), egui::PopupAnchor::Pointer).show(|ui| {
                ui.label(format!("Band {}  {}  {:+.1} dB  Q {:.2}", k + 1, fmt_hz(get(params, values, set, f_id)), g_id.map_or(0.0, |i| get(params, values, set, i)), q_id.map_or(0.0, |i| get(params, values, set, i))));
            });
        }
        if resp.clicked() && mods.alt {
            reset_band(params, k, set);
        }
    }
}

/// Alt-click: a band's frequency, gain and Q back to their defaults (its on / off stays).
fn reset_band(params: &[Param], k: usize, set: &mut Set) {
    let (_, f, g, q) = band_ids(k);
    for id in [Some(f), g, q].into_iter().flatten() {
        set.push((id, def(params, id)));
    }
}

// ---------------------------------------------------------------------------------------------
// Controls under the display

fn knob(ui: &mut egui::Ui, params: &[Param], values: &[f32], set: &mut Set, c: Pos2, d: f32, pid: u32, label: &str, log: bool) {
    let Some(p) = params.iter().find(|x| x.id == pid).cloned() else { return };
    let v = get(params, values, set, pid);
    let (lo, hi) = if log { (p.min.ln(), p.max.ln()) } else { (p.min, p.max) };
    let mut kv = if log { v.max(p.min).ln() } else { v };
    let shown = |x: f32| crate::pluginwin::fmt(&p, if log { x.exp() } else { x });
    let def = if log { p.default.ln() } else { p.default };
    if crate::synthui::silver_knob(ui, c, d, ui.id().with(("cv-knob", pid)), &mut kv, lo, hi, def, p.name, &shown) {
        set.push((pid, if log { kv.exp() } else { kv }));
    }
    ui.painter().text(c + vec2(0.0, d / 2.0 + 14.0), Align2::CENTER_CENTER, label, look::regular(11.0), DIM);
    ui.painter().text(c + vec2(0.0, d / 2.0 + 28.0), Align2::CENTER_CENTER, shown(kv), look::regular(11.0), TEXT);
}

/// A pop-up menu parameter with a caption above.
fn menu(ui: &mut egui::Ui, params: &[Param], values: &[f32], set: &mut Set, r: Rect, pid: u32, caption: &str) {
    let Some(p) = params.iter().find(|x| x.id == pid) else { return };
    ui.painter().text(pos2(r.min.x, r.min.y - 9.0), Align2::LEFT_CENTER, caption, look::regular(11.0), DIM);
    let cur = get(params, values, set, pid).round().max(0.0) as usize;
    ui.painter().rect_filled(r, 4.0, look::group_bg());
    ui.painter().text(r.left_center() + vec2(8.0, 0.0), Align2::LEFT_CENTER, p.choices.get(cur).copied().unwrap_or(""), look::regular(12.0), TEXT);
    if let Some(k) = crate::widgets::choice_slot(ui, r, ui.id().with(("cv-menu", pid)), cur, p.choices) {
        set.push((pid, k as f32));
    }
}

fn check(ui: &mut egui::Ui, params: &[Param], values: &[f32], set: &mut Set, r: Rect, pid: u32, label: &str) {
    let mut on = get(params, values, set, pid) > 0.5;
    ui.painter().text(r.left_center(), Align2::LEFT_CENTER, label, look::regular(12.0), TEXT);
    if crate::widgets::check_slot(ui, r, ui.id().with(("cv-check", pid)), &mut on) {
        set.push((pid, if on { 1.0 } else { 0.0 }));
    }
}

fn main_controls(ui: &mut egui::Ui, params: &[Param], values: &[f32], set: &mut Set, full: Rect, y: f32) {
    let x0 = full.min.x + 12.0;
    let room = get(params, values, set, 2).round().max(0.0) as usize;
    menu(ui, params, values, set, Rect::from_min_size(pos2(x0, y + 12.0), vec2(150.0, 24.0)), 2, "Room Type");
    let attack = if attack_builds_volume(room) { "Attack: volume build-up" } else { "Attack: density build-up" };
    ui.painter().text(pos2(x0, y + 50.0), Align2::LEFT_CENTER, attack, look::regular(11.0), DIM);
    check(ui, params, values, set, Rect::from_min_size(pos2(x0, y + 72.0), vec2(150.0, 22.0)), 15, "Freeze");
    let kx = x0 + 190.0;
    let step = ((full.max.x - 12.0 - kx) / 8.0).clamp(54.0, 76.0);
    let list: [(u32, &str, bool); 8] = [(7, "Attack", false), (8, "Size", false), (9, "Density", false), (10, "Distance", false), (5, "Decay", true), (3, "Predelay", false), (11, "Early/Late", false), (1, "Wet", false)];
    for (i, (id, label, log)) in list.into_iter().enumerate() {
        knob(ui, params, values, set, pos2(kx + step * (i as f32 + 0.5), y + 40.0), 44.0, id, label, log);
    }
    knob(ui, params, values, set, pos2(kx + step * 8.5 - 6.0, y + 40.0), 44.0, 0, "Dry", false);
}

fn details_controls(ui: &mut egui::Ui, params: &[Param], values: &[f32], set: &mut Set, full: Rect, y: f32) {
    let x0 = full.min.x + 12.0;
    let wfull = full.width() - 24.0;
    // Output EQ fields: one column per band, under the display
    let colw = (wfull - 90.0) / 6.0;
    check(ui, params, values, set, Rect::from_min_size(pos2(x0, y), vec2(80.0, 20.0)), EQ_ON, "EQ");
    for k in 0..6usize {
        let (on_id, f_id, g_id, q_id) = band_ids(k);
        let cx = x0 + 90.0 + colw * k as f32;
        let on = get(params, values, set, on_id) > 0.5;
        let col = if on { BAND[k] } else { OFF };
        ui.painter().rect_filled(Rect::from_min_size(pos2(cx, y), vec2(colw - 6.0, 3.0)), 1.5, col);
        let mut o = on;
        ui.painter().text(pos2(cx, y + 14.0), Align2::LEFT_CENTER, format!("Band {}", k + 1), look::regular(11.0), if on { TEXT } else { DIM });
        if crate::widgets::check_slot(ui, Rect::from_min_size(pos2(cx, y + 5.0), vec2(colw - 6.0, 18.0)), ui.id().with(("cv-bon", k)), &mut o) {
            set.push((on_id, if o { 1.0 } else { 0.0 }));
        }
        let mut row = y + 30.0;
        let mut field_row = |ui: &mut egui::Ui, set: &mut Set, id: u32, log: bool, name: &str| {
            field(ui, params, values, set, Rect::from_min_size(pos2(cx, row), vec2(colw - 6.0, 20.0)), id, log, name, col);
            row += 24.0;
        };
        field_row(ui, set, f_id, true, "Freq");
        if let Some(g) = g_id {
            field_row(ui, set, g, false, "Gain");
        }
        if let Some(q) = q_id {
            field_row(ui, set, q, true, "Q");
        }
        if k == 0 || k == 5 {
            let oid = if k == 0 { EQ + 2 } else { EQ + 22 };
            menu(ui, params, values, set, Rect::from_min_size(pos2(cx, row + 14.0), vec2(colw - 6.0, 20.0)), oid, "Slope");
        }
    }
    let y2 = y + 168.0;
    ui.painter().line_segment([pos2(x0, y2 - 10.0), pos2(x0 + wfull, y2 - 10.0)], Stroke::new(1.0, GRID));
    let list: [(u32, &str, bool); 4] = [(12, "Width", false), (18, "Mod Depth", false), (19, "Mod Speed", true), (21, "Smoothing", false)];
    for (i, (id, label, log)) in list.into_iter().enumerate() {
        knob(ui, params, values, set, pos2(x0 + 190.0 + 80.0 * (i as f32 + 0.5), y2 + 22.0), 40.0, id, label, log);
    }
    menu(ui, params, values, set, Rect::from_min_size(pos2(x0, y2 + 12.0), vec2(150.0, 22.0)), 16, "Quality");
    menu(ui, params, values, set, Rect::from_min_size(pos2(x0 + 190.0 + 80.0 * 4.0 + 12.0, y2 + 12.0), vec2(120.0, 22.0)), 20, "Mod Source");
    check(ui, params, values, set, Rect::from_min_size(pos2(x0, y2 + 56.0), vec2(150.0, 20.0)), 13, "Mono Maker");
    knob(ui, params, values, set, pos2(x0 + 190.0 + 40.0, y2 + 112.0), 40.0, 14, "Mono Freq", true);
}

/// An editable value under the display: drag up and down (Shift: fine), double-click or Alt-click
/// to reset.
#[allow(clippy::too_many_arguments)]
fn field(ui: &mut egui::Ui, params: &[Param], values: &[f32], set: &mut Set, r: Rect, pid: u32, log: bool, name: &str, col: Color32) {
    let Some(p) = params.iter().find(|x| x.id == pid).cloned() else { return };
    let v = get(params, values, set, pid);
    let id = ui.id().with(("cv-field", pid));
    let resp = ui.interact(r, id, Sense::click_and_drag());
    ui.painter().rect_filled(r, 3.0, if resp.hovered() || resp.dragged() { look::group_bg().gamma_multiply(1.3) } else { look::group_bg() });
    ui.painter().text(r.left_center() + vec2(5.0, 0.0), Align2::LEFT_CENTER, name, look::regular(10.0), DIM);
    let text = match p.unit {
        Unit::Hz => fmt_hz(v),
        _ => crate::pluginwin::fmt(&p, v),
    };
    ui.painter().text(r.right_center() - vec2(5.0, 0.0), Align2::RIGHT_CENTER, text, look::regular(11.0), col);
    if resp.dragged() {
        let fine = if ui.input(|i| i.modifiers.shift) { 0.2 } else { 1.0 };
        let dy = resp.drag_delta().y * fine;
        let nv = if log { v * (-dy * 0.01).exp() } else { v - dy * (p.max - p.min) / 200.0 };
        set.push((pid, nv.clamp(p.min, p.max)));
        ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeVertical);
    }
    let pts = crate::finescroll::points(ui, &resp);
    if pts != 0.0 {
        let nv = if log { v * (pts * 0.0025).exp() } else { crate::finescroll::fine_value(v, p.min, p.max, pts) };
        set.push((pid, nv.clamp(p.min, p.max)));
    }
    if resp.double_clicked() || (resp.clicked() && ui.input(|i| i.modifiers.alt)) {
        set.push((pid, p.default));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn params() -> Vec<Param> {
        let fx = lg_fx::chroma_verb::ChromaVerb::new(48000.0);
        lg_dsp::Plugin::params(&fx).to_vec()
    }

    #[test]
    fn bands_have_the_right_handles() {
        // band 1: cut with a Q; 2..5: gain and Q; 6: a cut without Q
        assert_eq!(band_ids(0), (EQ, EQ + 1, None, Some(EQ + 3)));
        assert_eq!(band_ids(1), (EQ + 4, EQ + 5, Some(EQ + 6), Some(EQ + 7)));
        assert_eq!(band_ids(4).2, Some(EQ + 18));
        assert_eq!(band_ids(5), (EQ + 20, EQ + 21, None, None));
        assert_eq!(BAND.len(), 6);
        assert!(BAND[0].r() > BAND[0].b() && BAND[2].g() > BAND[2].r() && BAND[3].b() > BAND[3].r());
    }

    #[test]
    fn alt_click_resets_a_band_and_the_curve_follows_the_gain() {
        let ps = params();
        let mut vals: Vec<f32> = ps.iter().map(|p| p.default).collect();
        let mut set: Set = Vec::new();
        reset_band(&ps, 2, &mut set);
        let ids: Vec<u32> = set.iter().map(|x| x.0).collect();
        assert_eq!(ids, vec![EQ + 9, EQ + 10, EQ + 11]);
        // a +12 dB boost at 500 Hz shows in the curve; none by default
        let i = ps.iter().position(|p| p.id == EQ + 10).unwrap();
        assert!(eq_db(&ps, &vals, &Vec::new(), 500.0).abs() < 0.5);
        vals[i] = 12.0;
        assert!(eq_db(&ps, &vals, &Vec::new(), 500.0) > 8.0);
    }

    #[test]
    fn damping_curve_follows_ratios() {
        let c = damping_curve([210.0, 530.0, 1960.0, 5500.0], [1.0, 1.0, 1.0, 0.5], [0.75, 2.0, 0.88, 0.89], 15000.0);
        assert!(c < 0.7 && c > 0.4, "{c}");
        let disp = Rect::from_min_size(pos2(0.0, 0.0), vec2(600.0, DISP_H));
        assert!(ratio_y(disp, 0.5) > ratio_y(disp, 2.0));
        assert!(x_of(disp, 100.0) < x_of(disp, 1000.0));
    }
}
