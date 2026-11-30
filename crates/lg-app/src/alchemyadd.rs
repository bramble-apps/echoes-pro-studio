//! Alchemy's Additive edit window (the source edit window's Additive page), as Logic's: the
//! Partial bar display (Overall, Vol / Tune / Pan / Phase, Mode One / All / Even / Fifths /
//! Octaves / Odd with ‹ ›, Shape Normal / Flat / Bright / Dark, Snap Pitch, the Breakpoint menu,
//! Image (PNG to additive), Clear; click sets a bar, vertical drags adjust, Shift-drag finer,
//! horizontal drags draw across partials, Command-drag scales a group logarithmically,
//! Control-click (or the secondary button) and dragging below the baseline zero partials; the
//! partial number bar selects; scroll bar with zoom ends) and the Partial envelope (snapshots with
//! Overall on, else the selected partial's own points; Detail; Mode Normal / Slide / Stretch;
//! ruler in seconds; click adds a point with interpolated values, double-click deletes, drag-select
//! averages several points in the bar display; loop and warp markers overlaid, warp markers snap
//! to points; scroll bar with zoom ends). Drawing into an empty source starts additive defaults.

#[allow(unused_imports)]
use crate::menuscroll::{PopupFit as _, ResponseFit as _, UiFit as _};
use std::sync::Arc;

use egui::{pos2, vec2, Align2, Color32, Rect, Sense, Stroke};
use lg_synth::alchemy_add::{self as ad, AddData, Field, Pt};
use lg_synth::alchemy_zones::{self as az, ZoneDoc};

use crate::alchemyedit::{fr, ft, scroll, small_btn, Ed};
use crate::alchemyrack::{self as rack, Ix, BLUE, ORANGE};
use crate::look;
use crate::synthui::{rgb, Pane};

const BG: Color32 = rgb(0x0f1822);
const BAR: Color32 = rgb(0x6c8db6);
const GRID: Color32 = rgb(0x22303f);

/// The Additive page's own state.
#[derive(Clone, Default)]
pub struct AddUi {
    pub overall: bool,
    pub field: Field,
    pub mode: usize,
    pub shape: usize,
    pub snap: bool,
    pub partial: usize,
    /// Selected envelope points (their times).
    pub sel: Vec<f32>,
    /// Detail (0–1; 1 shows every point); set: false until first shown (then 1).
    pub detail: f32,
    pub detail_set: bool,
    pub env_mode: usize,
    pub bars: (f32, f32),
    pub env: (f32, f32),
    /// The duration the envelope view was fitted to (a new length refits it).
    pub env_dur: f32,
    pub clip: Vec<Pt>,
    /// A drag in progress: bars (start value, last partial), envelope point (partial or
    /// snapshot, index / time), marquee start, warp marker.
    pub drag: Option<AddDrag>,
}

#[derive(Clone, Copy)]
pub enum AddDrag {
    Bars { start_y: f32, start_v: f32, last: usize },
    Zero,
    Point { t: f32, j: usize },
    Marquee(f32),
    Warp(usize),
}

/// Values shown on the bar display's vertical axis for each field.
fn range(f: Field) -> (f32, f32) {
    match f {
        Field::Amp => (0.0, 1.0),
        Field::Tune => (-12.0, 12.0),
        Field::Pan => (-1.0, 1.0),
        Field::Phase => (0.0, 1.0),
    }
}

/// Additive defaults for the source when content is first drawn: the Additive element on (VA
/// off), loop mode Continuous, Speed 100 %.
pub fn defaults(p: &mut Pane, s: u32) {
    p.put(277 + s, 1.0);
    p.put(293 + s, 1.0);
    p.put(297 + s, 0.0);
    p.put(309 + s, 0.0);
    p.put(313 + s, 0.0);
    p.put(az::SAMP_ON + s, 0.0);
    p.put(az::LOOP_MODE + s, 1.0);
    p.put(39 + s, 0.2);
}

fn data(doc: &mut ZoneDoc, s: usize) -> &mut AddData {
    Arc::make_mut(doc.src[s].add.get_or_insert_with(|| Arc::new(AddData::scratch())))
}

/// The page below the Main / Additive / Spectral buttons.
pub fn page(p: &mut Pane, ix: &Ix, ed: &mut Ed, doc: &mut ZoneDoc) {
    let s = ed.src;
    let mut ui = std::mem::take(&mut ed.add);
    if !ui.detail_set {
        ui.detail = 1.0;
        ui.detail_set = true;
    }
    let empty = doc.src[s].add.as_ref().is_none_or(|d| d.is_empty());
    let mut changed = false;
    header(p, ix, &mut ui, doc, s, &mut changed);
    bars(p, ix, &mut ui, ed, doc, s, empty, &mut changed);
    envelope(p, ix, &mut ui, ed, doc, s, &mut changed);
    if changed {
        ed.dirty = true;
    }
    ed.add = ui;
}

fn header(p: &mut Pane, _ix: &Ix, ui: &mut AddUi, doc: &mut ZoneDoc, s: usize, changed: &mut bool) {
    let y = 199.0;
    if small_btn(p, fr(p, 244.0, y, 56.0, 16.0), "Overall", ui.overall, "add-overall") {
        ui.overall = !ui.overall;
    }
    for (k, (n, f)) in [("Vol", Field::Amp), ("Tune", Field::Tune), ("Pan", Field::Pan), ("Phase", Field::Phase)].into_iter().enumerate() {
        if small_btn(p, fr(p, 310.0 + k as f32 * 42.0, y, 41.0, 16.0), n, ui.field == f, ("add-field", k)) {
            ui.field = f;
        }
    }
    ft(p, 488.0, y + 8.0, Align2::LEFT_CENTER, "Mode", 9.5, p.skin.dim);
    let mr = fr(p, 518.0, y, 70.0, 16.0);
    let resp = rack::field_btn(p, mr, ad::MODES[ui.mode], "add-mode", true);
    egui::Popup::menu(&resp).show_fit(|m| {
        for (k, n) in ad::MODES.iter().enumerate() {
            if m.selectable_label(ui.mode == k, *n).clicked() {
                ui.mode = k;
            }
        }
    });
    let d = rack::arrows(p, fr(p, 590.0, y, 30.0, 16.0), "add-mode-step");
    if d != 0 {
        ui.mode = (ui.mode as i32 + d).rem_euclid(ad::MODES.len() as i32) as usize;
    }
    ft(p, 628.0, y + 8.0, Align2::LEFT_CENTER, "Shape", 9.5, p.skin.dim);
    let sr = fr(p, 660.0, y, 66.0, 16.0);
    let resp = rack::field_btn(p, sr, ad::SHAPES[ui.shape], "add-shape", true);
    egui::Popup::menu(&resp).show_fit(|m| {
        for (k, n) in ad::SHAPES.iter().enumerate() {
            if m.selectable_label(ui.shape == k, *n).clicked() {
                ui.shape = k;
            }
        }
    });
    // Snap Pitch: shown only with Tune
    if ui.field == Field::Tune && small_btn(p, fr(p, 734.0, y, 64.0, 16.0), "Snap Pitch", ui.snap, "add-snap") {
        ui.snap = !ui.snap;
    }
    // the Breakpoint menu
    let br = fr(p, 806.0, y, 76.0, 16.0);
    let resp = rack::field_btn(p, br, "Breakpoint", "add-bp", true);
    let name = match ui.field {
        Field::Tune => "Pitch",
        Field::Pan => "Pan",
        _ => "Amp",
    };
    let only = if ui.field == Field::Phase { Field::Amp } else { ui.field };
    egui::Popup::menu(&resp).show_fit(|m| {
        let Some(d) = doc.src[s].add.clone() else {
            m.label("No additive data");
            return;
        };
        let sel = if ui.sel.is_empty() { d.times().into_iter().take(1).collect() } else { ui.sel.clone() };
        if m.button("Copy from Breakpoint").clicked() {
            if let Some(&t) = sel.first() {
                ui.clip = d.copy_breakpoint(t);
            }
        }
        let can = !ui.clip.is_empty();
        if m.add_enabled(can, egui::Button::new("Paste Breakpoints")).clicked() {
            data(doc, s).paste_breakpoint(&ui.clip, &sel, None);
            *changed = true;
        }
        if m.add_enabled(can, egui::Button::new(format!("Paste Breakpoints {name} Data"))).clicked() {
            data(doc, s).paste_breakpoint(&ui.clip, &sel, Some(only));
            *changed = true;
        }
        if m.add_enabled(can, egui::Button::new(format!("Paste All Breakpoints {name} Data"))).clicked() {
            let all = d.times();
            data(doc, s).paste_breakpoint(&ui.clip, &all, Some(only));
            *changed = true;
        }
    });
    if small_btn(p, fr(p, 890.0, y, 52.0, 16.0), "Image", false, "add-image") {
        p.actions.push(format!("zA-image:{s}"));
    }
    if small_btn(p, fr(p, 948.0, y, 52.0, 16.0), "Clear", false, "add-clear") {
        if let Some(a) = doc.src[s].add.as_mut() {
            Arc::make_mut(a).clear();
        }
        ui.sel.clear();
        *changed = true;
    }
}

#[allow(clippy::too_many_arguments)]
fn bars(p: &mut Pane, ix: &Ix, ui: &mut AddUi, ed: &mut Ed, doc: &mut ZoneDoc, s: usize, empty: bool, changed: &mut bool) {
    let area = fr(p, 244.0, 220.0, 810.0, 214.0);
    let pt = p.ui.painter().clone();
    pt.rect_filled(area, 2.0, BG);
    let d = doc.src[s].add.clone().unwrap_or_default();
    let n = d.count();
    let total = ad::MAXP as f32;
    if ui.bars.1 <= ui.bars.0 {
        ui.bars = (0.0, (n.max(32) as f32).min(total));
    }
    let (lo, hi) = ui.bars;
    let bw = area.width() / (hi - lo);
    let (vlo, vhi) = range(ui.field);
    let yv = |v: f32| area.max.y - (v - vlo) / (vhi - vlo) * area.height();
    let vy = |y: f32| vlo + (area.max.y - y) / area.height() * (vhi - vlo);
    let all = d.times();
    let times: Vec<f32> = if ui.overall || ui.sel.is_empty() { all.clone() } else { ui.sel.clone() };
    let num = rack::g(p, ix, lg_synth::alchemy_partials::id(s, lg_synth::alchemy_partials::A_NUM)).round() as usize;
    if vlo < 0.0 {
        pt.line_segment([pos2(area.min.x, yv(0.0)), pos2(area.max.x, yv(0.0))], Stroke::new(1.0, GRID));
    }
    for k in lo.floor() as usize..(hi.ceil() as usize).min(ad::MAXP) {
        let x0 = area.min.x + (k as f32 - lo) * bw;
        if k < n {
            let v = d.average(k, &times, ui.field);
            let base = if vlo < 0.0 { 0.0 } else { vlo };
            let (a, b) = (yv(base), yv(v));
            let r = Rect::from_min_max(pos2(x0 + bw * 0.15, a.min(b)), pos2(x0 + bw * 0.85, a.max(b).max(a.min(b) + 1.0)));
            // partials above Num Partials aren't heard: dimmed
            let col = if k == ui.partial { ORANGE } else if k >= num { rgb(0x34465a) } else { BAR };
            pt.rect_filled(r.intersect(area), 0.0, col);
        }
    }
    if empty {
        pt.text(area.center(), Align2::CENTER_CENTER, "Click or drag to draw partials (additive from scratch), or Image to import a PNG", look::regular(11.0), p.skin.dim);
    }
    // the partial number bar: a click selects a partial
    let nb = fr(p, 244.0, 436.0, 810.0, 12.0);
    pt.rect_filled(nb, 0.0, rgb(0x1b1e23));
    let step = ((24.0 / bw).ceil() as usize).max(1);
    for k in (lo.floor() as usize..(hi.ceil() as usize).min(ad::MAXP)).filter(|k| (k + 1) % step == 0 || *k == 0) {
        let x = area.min.x + (k as f32 - lo + 0.5) * bw;
        pt.text(pos2(x, nb.center().y), Align2::CENTER_CENTER, format!("{}", k + 1), look::regular(8.5), p.skin.dim);
    }
    let nresp = p.ui.interact(nb, egui::Id::unique(("alch-add-num", p.t)), Sense::click());
    if nresp.clicked()
        && let Some(pp) = nresp.interact_pointer_pos()
    {
        ui.partial = ((pp.x - area.min.x) / bw + lo).floor().clamp(0.0, total - 1.0) as usize;
    }
    let resp = p.ui.interact(area, egui::Id::unique(("alch-add-bars", p.t)), Sense::click_and_drag());
    let Some(pp) = resp.interact_pointer_pos().or(resp.hover_pos()) else { return };
    let k = ((pp.x - area.min.x) / bw + lo).floor().clamp(0.0, total - 1.0) as usize;
    if resp.hovered() {
        let v = if k < n { d.average(k, &times, ui.field) } else { 0.0 };
        pt.text(area.min + vec2(6.0, 4.0), Align2::LEFT_TOP, format!("Partial {}  {}", k + 1, shown(ui.field, v)), look::regular(10.0), Color32::WHITE);
    }
    let m = p.ui.input(|i| i.modifiers);
    let ctrl_click = resp.secondary_clicked() || (resp.clicked() && m.ctrl && !m.command);
    if ctrl_click {
        if k < n {
            data(doc, s).zero(k, &times);
            *changed = true;
        }
        return;
    }
    if resp.drag_started_by(egui::PointerButton::Secondary) {
        ui.drag = Some(AddDrag::Zero);
    }
    if resp.drag_started_by(egui::PointerButton::Primary) || resp.clicked() {
        if empty {
            // first drawing: the source switches to additive defaults
            defaults(p, s as u32);
        }
        ui.partial = k;
        let v0 = if k < n { d.average(k, &times, ui.field) } else { 0.0 };
        ui.drag = Some(AddDrag::Bars { start_y: pp.y, start_v: v0, last: k });
        if resp.clicked() {
            ui.drag = None;
        }
        let v = vy(pp.y);
        set_bar(doc, s, ui, k, v, &times, m.command, changed);
        if empty {
            ui.bars = (0.0, 32.0);
        }
    }
    if resp.dragged() {
        match ui.drag {
            Some(AddDrag::Zero) => {
                if k < data(doc, s).count() {
                    data(doc, s).zero(k, &times);
                    *changed = true;
                }
            }
            Some(AddDrag::Bars { start_y, start_v, last }) => {
                let v = if m.shift { start_v + (vy(pp.y) - vy(start_y)) * 0.1 } else { vy(pp.y) };
                // across the display: each partial passed takes the pointer's value
                let (a, b) = (last.min(k), last.max(k));
                for kk in a..=b {
                    if ui.field == Field::Amp && pp.y > area.max.y {
                        if kk < data(doc, s).count() {
                            data(doc, s).zero(kk, &times);
                        }
                        *changed = true;
                    } else {
                        set_bar(doc, s, ui, kk, v, &times, m.command, changed);
                    }
                }
                ui.partial = k;
                ui.drag = Some(AddDrag::Bars { start_y, start_v, last: k });
            }
            _ => {}
        }
    }
    if resp.drag_stopped() {
        ui.drag = None;
    }
    ui.bars = scroll(p, ed, fr(p, 244.0, 450.0, 810.0, 8.0), 2, ui.bars, total, 4.0);
}

#[allow(clippy::too_many_arguments)]
fn set_bar(doc: &mut ZoneDoc, s: usize, ui: &AddUi, k: usize, v: f32, times: &[f32], log: bool, changed: &mut bool) {
    let (lo, hi) = range(ui.field);
    let mut v = v.clamp(lo, hi);
    if ui.field == Field::Tune && ui.snap {
        v = v.round();
    }
    data(doc, s).edit(k, ui.field, v, times, ui.mode, ui.shape, log);
    *changed = true;
}

fn shown(f: Field, v: f32) -> String {
    match f {
        Field::Amp => format!("{:.1} dB", 20.0 * v.max(1e-5).log10()),
        Field::Tune => format!("{v:+.2} st"),
        Field::Pan => format!("{:+.0}", v * 100.0),
        Field::Phase => format!("{:.0}°", v * 360.0),
    }
}

/// The points the envelope shows: with Overall the snapshots (their summed levels), else the
/// selected partial's own points; Detail thins them (100 % all).
fn env_points(d: &AddData, ui: &AddUi) -> Vec<(f32, f32, usize)> {
    let pts: Vec<(f32, f32, usize)> = if ui.overall {
        let all = d.times();
        let sums: Vec<f32> = all.iter().map(|&t| (0..d.count()).map(|k| ad::eval(&d.partials[k], t).amp).sum()).collect();
        let pk = sums.iter().cloned().fold(1e-6, f32::max);
        all.iter().zip(sums).enumerate().map(|(j, (&t, s))| (t, s / pk, j)).collect()
    } else {
        let f = if ui.field == Field::Phase { Field::Amp } else { ui.field };
        d.partials.get(ui.partial).map(|e| e.iter().enumerate().map(|(j, p)| (p.t, d.value(ui.partial, p.t, f), j)).collect()).unwrap_or_default()
    };
    if ui.detail >= 0.999 || pts.len() <= 2 {
        return pts;
    }
    let keep = ((pts.len() as f32 * ui.detail).round() as usize).max(2);
    let last = pts.len() - 1;
    let mut out = Vec::new();
    let mut prev = usize::MAX;
    for (i, p) in pts.into_iter().enumerate() {
        let b = i * keep / (last + 1);
        if b != prev || i == last {
            out.push(p);
            prev = b;
        }
    }
    out
}

#[allow(clippy::too_many_arguments)]
fn envelope(p: &mut Pane, ix: &Ix, ui: &mut AddUi, ed: &mut Ed, doc: &mut ZoneDoc, s: usize, changed: &mut bool) {
    let y = 466.0;
    ft(p, 244.0, y + 8.0, Align2::LEFT_CENTER, if ui.overall { "Partial Envelope: all partials" } else { "Partial Envelope" }, 10.5, p.skin.dim);
    if !ui.overall {
        ft(p, 400.0, y + 8.0, Align2::LEFT_CENTER, &format!("Partial {}", ui.partial + 1), 10.5, Color32::WHITE);
    }
    ft(p, 760.0, y + 8.0, Align2::LEFT_CENTER, "Mode", 9.5, p.skin.dim);
    let resp = rack::field_btn(p, fr(p, 790.0, y, 76.0, 16.0), ad::ENV_MODES[ui.env_mode], "add-envmode", true);
    egui::Popup::menu(&resp).show_fit(|m| {
        for (k, n) in ad::ENV_MODES.iter().enumerate() {
            if m.selectable_label(ui.env_mode == k, *n).clicked() {
                ui.env_mode = k;
            }
        }
    });
    ft(p, 880.0, y + 8.0, Align2::LEFT_CENTER, "Detail", 9.5, p.skin.dim);
    let kr = fr(p, 912.0, y - 10.0, 30.0, 34.0);
    let mut det = ui.detail * 100.0;
    if crate::widgets::knob(p.ui, kr, egui::Id::unique(("alch-add-detail", p.t)), &mut det, 0.0, 100.0, 100.0, "", &|v| format!("{v:.0} %")) {
        ui.detail = det / 100.0;
    }
    ft(p, 944.0, y + 8.0, Align2::LEFT_CENTER, &format!("{:.0} %", ui.detail * 100.0), 9.5, p.skin.text);
    let ruler = fr(p, 244.0, 488.0, 810.0, 12.0);
    let area = fr(p, 244.0, 502.0, 810.0, 248.0);
    let pt = p.ui.painter().clone();
    pt.rect_filled(ruler, 0.0, rgb(0x1b1e23));
    pt.rect_filled(area, 2.0, BG);
    let d = doc.src[s].add.clone().unwrap_or_default();
    let dur = d.duration().max(0.1);
    if ui.env.1 <= ui.env.0 || ui.env.1 > dur * 1.0001 || (ui.env_dur - dur).abs() > 1e-4 {
        ui.env = (0.0, dur);
        ui.env_dur = dur;
    }
    let (t0, t1) = ui.env;
    let tx = |t: f32| area.min.x + (t - t0) / (t1 - t0) * area.width();
    let xt = |x: f32| t0 + (x - area.min.x) / area.width() * (t1 - t0);
    let f = if ui.overall || ui.field == Field::Phase { Field::Amp } else { ui.field };
    let (vlo, vhi) = range(f);
    let yv = |v: f32| area.max.y - (v - vlo) / (vhi - vlo) * area.height();
    let vy = |y: f32| vlo + (area.max.y - y) / area.height() * (vhi - vlo);
    // the ruler in seconds
    let span = t1 - t0;
    let tick = [0.01, 0.02, 0.05, 0.1, 0.2, 0.5, 1.0, 2.0, 5.0, 10.0].into_iter().find(|&s| span / s <= 12.0).unwrap_or(20.0);
    let mut t = (t0 / tick).ceil() * tick;
    while t <= t1 {
        let x = tx(t);
        pt.line_segment([pos2(x, ruler.max.y - 4.0), pos2(x, ruler.max.y)], Stroke::new(1.0, p.skin.dim));
        pt.text(pos2(x + 2.0, ruler.center().y), Align2::LEFT_CENTER, format!("{t:.2} s"), look::regular(8.5), p.skin.dim);
        pt.line_segment([pos2(x, area.min.y), pos2(x, area.max.y)], Stroke::new(1.0, GRID));
        t += tick;
    }
    // loop markers (the source's Loop Start / End) and the warp markers
    let ls = rack::g(p, ix, az::LOOP_START + s as u32) * d.duration();
    let le = rack::g(p, ix, az::LOOP_END + s as u32) * d.duration();
    if !d.is_empty() && rack::g(p, ix, az::LOOP_MODE + s as u32) >= 0.5 {
        pt.rect_filled(Rect::from_min_max(pos2(tx(ls), area.min.y), pos2(tx(le).max(tx(ls) + 1.0), area.min.y + 4.0)), 0.0, rgb(0xe8c547));
        for x in [tx(ls), tx(le)] {
            pt.line_segment([pos2(x, area.min.y), pos2(x, area.max.y)], Stroke::new(1.0, rgb(0xe8c547)));
        }
    }
    for (i, &w) in d.markers.iter().enumerate() {
        let x = tx(w);
        pt.line_segment([pos2(x, area.min.y), pos2(x, area.max.y)], Stroke::new(1.0, rgb(0x9aa0a8)));
        let h = Rect::from_center_size(pos2(x, area.min.y + 8.0), vec2(12.0, 12.0));
        pt.rect_filled(h, 2.0, rgb(0x9aa0a8));
        pt.text(h.center(), Align2::CENTER_CENTER, format!("{}", i + 1), look::regular(8.0), Color32::BLACK);
    }
    // the envelope: straight segments only
    let pts = env_points(&d, ui);
    let line: Vec<egui::Pos2> = pts.iter().map(|&(t, v, _)| pos2(tx(t), yv(v))).collect();
    if line.len() > 1 {
        pt.with_clip_rect(area).add(egui::Shape::line(line.clone(), Stroke::new(1.5, BLUE)));
    }
    for (&(t, _, _), q) in pts.iter().zip(&line) {
        let sel = ui.sel.iter().any(|&x| (x - t).abs() < 1e-5);
        if area.expand(3.0).contains(*q) {
            pt.circle_filled(*q, if sel { 4.0 } else { 3.0 }, if sel { ORANGE } else { Color32::WHITE });
        }
    }
    let resp = p.ui.interact(area, egui::Id::unique(("alch-add-env", p.t)), Sense::click_and_drag());
    let hover = resp.hover_pos();
    if let Some(h) = hover {
        pt.text(area.min + vec2(6.0, 4.0), Align2::LEFT_TOP, format!("{:.3} s  {}", xt(h.x), shown(f, vy(h.y))), look::regular(10.0), Color32::WHITE);
    }
    let near = |pos: egui::Pos2| pts.iter().zip(&line).filter(|(_, q)| q.distance(pos) < 7.0).map(|(p, _)| *p).next();
    let warp_near = |pos: egui::Pos2| d.markers.iter().position(|&w| (tx(w) - pos.x).abs() < 6.0 && (pos.y - area.min.y) < 16.0);
    if resp.double_clicked()
        && let Some(pos) = resp.interact_pointer_pos()
        && let Some((t, _, j)) = near(pos)
    {
        let dd = data(doc, s);
        if ui.overall {
            dd.delete_snapshot(t);
        } else {
            dd.delete_point(ui.partial, j);
        }
        ui.sel.clear();
        *changed = true;
        return;
    }
    if resp.clicked()
        && let Some(pos) = resp.interact_pointer_pos()
    {
        if let Some((t, _, _)) = near(pos) {
            ui.sel = vec![t];
        } else if !d.is_empty() {
            // a new point, its values between its neighbours
            let t = xt(pos.x).clamp(0.0, d.duration());
            let dd = data(doc, s);
            if ui.overall {
                dd.add_snapshot(t);
            } else {
                dd.point_at(ui.partial, t);
            }
            ui.sel = vec![t];
            *changed = true;
        }
    }
    if resp.drag_started()
        && let Some(pos) = resp.interact_pointer_pos()
    {
        ui.drag = if let Some(i) = warp_near(pos) {
            Some(AddDrag::Warp(i))
        } else if let Some((t, _, j)) = near(pos) {
            ui.sel = vec![t];
            Some(AddDrag::Point { t, j })
        } else {
            Some(AddDrag::Marquee(xt(pos.x)))
        };
    }
    if resp.dragged()
        && let Some(pos) = resp.interact_pointer_pos()
    {
        match ui.drag {
            Some(AddDrag::Warp(i)) => {
                // warp markers snap to the envelope's points
                let t = xt(pos.x);
                let snap = d.times().into_iter().min_by(|a, b| (a - t).abs().total_cmp(&(b - t).abs())).unwrap_or(t);
                let dd = data(doc, s);
                if let Some(m) = dd.markers.get_mut(i) {
                    *m = snap;
                }
                *changed = true;
                // setting warp markers by hand turns Auto Align off
                p.put(lg_synth::alchemy::MORPH + 5, 0.0);
            }
            Some(AddDrag::Point { t, j }) => {
                let nt = if ui.env_mode == 2 || resp.drag_delta().x.abs() > 0.0 { xt(pos.x).max(0.0) } else { t };
                let v = vy(pos.y);
                let dd = data(doc, s);
                let moved_t;
                if ui.overall {
                    // vertical: every partial of the snapshot scales; horizontal: the snapshot moves
                    if ui.env_mode != 2 {
                        let sum: f32 = (0..dd.count()).map(|k| ad::eval(&dd.partials[k], t).amp).sum();
                        let pk = dd.times().iter().map(|&x| (0..dd.count()).map(|k| ad::eval(&dd.partials[k], x).amp).sum::<f32>()).fold(1e-6, f32::max);
                        let ratio = (v.max(0.0) * pk) / sum.max(1e-6);
                        if ratio.is_finite() {
                            for k in 0..dd.count() {
                                let jj = dd.point_at(k, t);
                                let a = &mut dd.partials[k][jj].amp;
                                *a = (*a * ratio).clamp(0.0, 1.0);
                            }
                        }
                    }
                    dd.move_snapshot(t, nt, ui.env_mode);
                    moved_t = dd.times().into_iter().min_by(|a, b| (a - nt).abs().total_cmp(&(b - nt).abs())).unwrap_or(nt);
                } else {
                    let k = ui.partial;
                    if ui.env_mode != 2
                        && let Some(pnt) = dd.partials.get_mut(k).and_then(|e| e.get_mut(j))
                    {
                        let (lo, hi) = range(f);
                        let mut v = v.clamp(lo, hi);
                        if f == Field::Tune && ui.snap {
                            v = v.round();
                        }
                        match f {
                            Field::Tune => pnt.tune = v,
                            Field::Pan => pnt.pan = v,
                            _ => pnt.amp = v,
                        }
                    }
                    dd.move_point(k, j, nt, ui.env_mode);
                    moved_t = dd.partials.get(k).and_then(|e| e.get(j)).map(|p| p.t).unwrap_or(nt);
                    // first and last points stay silent
                    if let Some(e) = dd.partials.get_mut(k) {
                        if let Some(p) = e.first_mut() {
                            p.amp = 0.0;
                        }
                        if let Some(p) = e.last_mut() {
                            p.amp = 0.0;
                        }
                    }
                }
                ui.sel = vec![moved_t];
                ui.drag = Some(AddDrag::Point { t: moved_t, j });
                *changed = true;
            }
            Some(AddDrag::Marquee(a)) => {
                let b = xt(pos.x);
                let (lo, hi) = (a.min(b), a.max(b));
                pt.rect_filled(Rect::from_min_max(pos2(tx(lo), area.min.y), pos2(tx(hi), area.max.y)), 0.0, Color32::from_rgba_unmultiplied(70, 166, 214, 40));
                ui.sel = pts.iter().map(|p| p.0).filter(|&t| t >= lo && t <= hi).collect();
            }
            _ => {}
        }
    }
    if resp.drag_stopped() {
        ui.drag = None;
    }
    ui.env = scroll(p, ed, fr(p, 244.0, 754.0, 810.0, 8.0), 3, ui.env, dur, dur / 200.0);
}

/// Image ▸ a PNG to additive data for source `s` (the source switches to additive defaults).
pub fn import_image(path: &std::path::Path) -> Option<AddData> {
    let img = image::open(path).ok()?.to_luma32f();
    let (w, h) = (img.width() as usize, img.height() as usize);
    Some(AddData::from_image(w, h, &|x, y| img.get_pixel(x as u32, y as u32).0[0]))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detail_thins_points() {
        let mut d = AddData::scratch();
        for k in 0..40 {
            d.add_snapshot(0.05 + k as f32 * 0.02);
        }
        let mut ui = AddUi { overall: true, detail: 1.0, ..Default::default() };
        let all = env_points(&d, &ui).len();
        ui.detail = 0.25;
        let some = env_points(&d, &ui).len();
        assert!(some < all / 2 && some >= 2, "{some} of {all}");
    }
}
