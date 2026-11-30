//! Channel EQ's and Linear Phase EQ's editor view, as Logic's (measured on its screenshot at
//! 100 %): the band buttons (each band's type icon in its colour, click = on / off) above the
//! graphic display; the analyzer scale at the left (its top and range), the EQ scale at the
//! right (dB Scale Mode, offset by dragging), the master Gain slider; each band's curve in its
//! colour and the sum; under the pointer a band lights up with its Frequency / Gain / Q fields.
//!
//! Editing in the display: click a band to select it (the background deselects; while one is
//! selected, other points inside its area can't be picked); drag inside the band = frequency and
//! gain; its control point = frequency only (bands 1 and 8: frequency and Q); its horizontal line
//! = gain (the DSP couples Q when Q-Couple is on); its vertical lines = Q (bands 1 and 8: drag
//! them vertically for the slope); where they meet = gain and Q; Command (Ctrl here) constrains
//! a drag to one axis; Option-Command = Q and frequency; the wheel over a selected band = Q.
//! Fields drag vertically or take a typed value (double-click). Below: Analyzer (PRE / POST),
//! Q-Couple, HQ, Processing. Control-click (right-click here) the display, Analyzer or Q-Couple
//! for their options (dB Scale Mode, Visualize Master Gain, Analyzer Mode / Resolution, Gain-Q
//! Couple Strength). The settings live in the plug-in's parameters (lg_fx::channel_eq).

#[allow(unused_imports)]
use crate::menuscroll::{PopupFit as _, ResponseFit as _, UiFit as _};
use egui::{Align2, Color32, CursorIcon, Pos2, Rect, Sense, Stroke, Vec2, pos2, vec2};
use lg_dsp::{Param, Plugin};
use lg_fx::channel_eq::*;

use crate::look;

/// Logic's band colours (1 red … 8 pink); bands that are off are grey.
const COLORS: [(u8, u8, u8); 8] = [(214, 92, 84), (214, 138, 58), (206, 210, 84), (126, 214, 102), (108, 214, 162), (122, 176, 222), (172, 138, 222), (218, 112, 182)];
const OFF: Color32 = Color32::from_rgb(72, 87, 106);
const BODY_H: f32 = 407.0;

fn color(k: usize, on: bool) -> Color32 {
    if on { Color32::from_rgb(COLORS[k].0, COLORS[k].1, COLORS[k].2) } else { OFF }
}

fn fmt_freq(f: f32) -> String {
    if f < 100.0 { format!("{f:.1}") } else { format!("{f:.0}") }
}

/// The layout, from the body's rectangle: the plug-in window's (full window width, measured on
/// Logic's window at 100 %) or the Smart Controls EQ view's (Logic's Smart Controls EQ measured
/// at 708 × 282 pt, EQ-MEASURED.md), which scales as ONE graphic: every position, type size,
/// icon, node and button by the same factor `s`, centred in the pane.
#[derive(Clone, Copy, Debug)]
struct Geo {
    body: Rect,
    disp: Rect,
    compact: bool,
    /// The band buttons' row, the table's three rows, the button row (y, absolute).
    icon_y: f32,
    rows: [f32; 3],
    btn_y: f32,
    btn_h: f32,
    /// Gain's label and value (y), the master slider's x.
    gain_rows: [f32; 2],
    gain_x: f32,
    /// The scales' x (left, right).
    scale_x: [f32; 2],
    /// The uniform scale (1 = Logic's size); `fk`: type size relative to the window's.
    s: f32,
    fk: f32,
    /// A band icon's half width, half height, stroke; its highlight box.
    icon: (f32, f32, f32),
    icon_box: Vec2,
    /// Control point radius (lit), table cell (width, row height), the lit band's cell box.
    node: (f32, f32),
    cell: Vec2,
    hot_cell: Vec2,
    /// The bottom row: Analyzer, Q-Couple, HQ, Processing pop-up (x, width; absolute x),
    /// the Processing label's x.
    btns: [(f32, f32); 4],
    proc_label: f32,
    /// The Gain slider knob's radius; the "+" / "−" marks' distance from the display.
    gain_knob: f32,
    marks: (f32, f32),
}

/// Logic's Smart Controls EQ graphic (points at 100 %).
pub const SC_EQ_SIZE: Vec2 = vec2(708.0, 282.0);
/// The smallest scale the Smart Controls EQ is drawn at (the pane stops shrinking there).
pub const SC_EQ_MIN_SCALE: f32 = 0.7;

impl Geo {
    fn new(body: Rect) -> Geo {
        let w = body.width();
        let disp = Rect::from_min_max(pos2(body.min.x + 38.0, body.min.y + 45.0), pos2(body.min.x + w - 87.0, body.min.y + 291.0));
        let y = |v: f32| body.min.y + v;
        let x = |v: f32| body.min.x + v;
        Geo {
            body,
            disp,
            compact: false,
            icon_y: y(18.0),
            rows: [y(314.0), y(335.0), y(356.0)],
            btn_y: y(386.0),
            btn_h: 26.0,
            gain_rows: [y(311.0), y(335.0)],
            gain_x: body.max.x - 32.0,
            scale_x: [x(20.0), disp.max.x + 24.0],
            s: 1.0,
            fk: 1.0,
            icon: (15.0, 8.0, 1.3),
            icon_box: vec2(60.0, 22.0),
            node: (5.0, 6.0),
            cell: vec2(100.0, 20.0),
            hot_cell: vec2(60.0, 66.0),
            btns: [(x(37.0), 100.0), (x(143.0), 77.0), (x(226.0), 37.0), (x(356.0), 108.0)],
            proc_label: x(276.0),
            gain_knob: 8.0,
            marks: (21.0, 10.0),
        }
    }

    /// The scale of the Smart Controls EQ in a pane body `r` (never below the minimum).
    fn compact_scale(r: Rect) -> f32 {
        (r.width() / SC_EQ_SIZE.x).min(r.height() / SC_EQ_SIZE.y).max(SC_EQ_MIN_SCALE)
    }

    /// The Smart Controls EQ in `r`: Logic's 708 × 282 graphic at one scale, centred.
    fn compact(r: Rect) -> Geo {
        let s = Geo::compact_scale(r);
        let body = Rect::from_center_size(r.center(), SC_EQ_SIZE * s);
        let o = body.min;
        let x = |v: f32| o.x + v * s;
        let y = |v: f32| o.y + v * s;
        let disp = Rect::from_min_max(pos2(x(24.0), y(31.0)), pos2(x(648.0), y(200.0)));
        Geo {
            body,
            disp,
            compact: true,
            icon_y: y(14.0),
            rows: [y(217.0), y(231.0), y(246.0)],
            btn_y: y(266.5),
            btn_h: 17.0 * s,
            gain_rows: [y(215.0), y(231.0)],
            gain_x: x(686.0),
            scale_x: [x(13.0), x(664.0)],
            s,
            fk: 0.76 * s,
            icon: (10.0 * s, 5.0 * s, (1.0 * s).max(0.8)),
            icon_box: vec2(30.0, 18.0) * s,
            node: (4.0 * s, 5.0 * s),
            cell: vec2(76.0, 13.0) * s,
            hot_cell: vec2(54.0, 45.0) * s,
            btns: [(x(24.0), 69.0 * s), (x(98.0), 52.0 * s), (x(155.0), 25.0 * s), (x(245.0), 74.0 * s)],
            proc_label: x(190.0),
            gain_knob: 6.0 * s,
            marks: (14.0 * s, 8.0 * s),
        }
    }

    /// A font size (the window's size given) for the layout.
    fn font(&self, v: f32) -> f32 {
        v * self.fk
    }
    fn x(&self, f: f32) -> f32 {
        self.disp.min.x + (f.clamp(20.0, 20000.0) / 20.0).log10() / 3.0 * self.disp.width()
    }
    fn f(&self, x: f32) -> f32 {
        20.0 * 10f32.powf(((x - self.disp.min.x) / self.disp.width()).clamp(0.0, 1.0) * 3.0)
    }
    fn col(&self, k: usize) -> f32 {
        let inset = if self.compact { 26.0 } else { 38.0 };
        self.disp.min.x + inset + k as f32 * (self.disp.width() - 2.0 * inset) / 7.0
    }
}

/// The EQ scale: (half span dB, warped).
fn eq_scale(mode: usize, offset: f32) -> (f32, bool) {
    let half = [6.0, 15.0, 30.0, 30.0][mode.min(3)] * 2f32.powf(-offset / 10.0);
    (half.clamp(1.0, 60.0), mode == 3)
}

fn gain_y(g: &Geo, db: f32, (half, warped): (f32, bool)) -> f32 {
    let t = (db / half).clamp(-1.2, 1.2);
    let t = if warped { t.signum() * t.abs().sqrt() } else { t };
    g.disp.center().y - t * g.disp.height() / 2.0
}

fn y_gain(g: &Geo, y: f32, (half, warped): (f32, bool)) -> f32 {
    let t = (g.disp.center().y - y) / (g.disp.height() / 2.0);
    let t = if warped { t.signum() * t * t } else { t };
    t * half
}

/// A band's area (Hz): peaks span their bandwidth, shelves and cuts reach the edge.
fn area(k: usize, f: f32, q: f32) -> (f32, f32) {
    let half = (1.0 / (2.0 * q.max(0.05))).asinh() / std::f32::consts::LN_2;
    match k {
        0 => (20.0, f * 2.0),
        7 => (f / 2.0, 20000.0),
        1 => (20.0, f * 2f32.powf(half.max(0.5))),
        6 => (f / 2f32.powf(half.max(0.5)), 20000.0),
        _ => (f / 2f32.powf(half), f * 2f32.powf(half)),
    }
}

/// Draws the band type icon (cut, shelf, bell) in `r`.
fn band_icon(p: &egui::Painter, k: usize, c: Pos2, col: Color32, (w, h, sw): (f32, f32, f32)) {
    let s = Stroke::new(sw, col);
    let pts: Vec<Pos2> = match k {
        0 => vec![pos2(c.x - w, c.y + h), pos2(c.x - w * 0.3, c.y - h * 0.6), pos2(c.x + w * 0.1, c.y - h)],
        7 => vec![pos2(c.x - w * 0.1, c.y - h), pos2(c.x + w * 0.3, c.y - h * 0.6), pos2(c.x + w, c.y + h)],
        1 => vec![pos2(c.x - w, c.y - h), pos2(c.x - w * 0.2, c.y - h), pos2(c.x + w * 0.2, c.y), pos2(c.x + w, c.y)],
        6 => vec![pos2(c.x - w, c.y), pos2(c.x - w * 0.2, c.y), pos2(c.x + w * 0.2, c.y - h), pos2(c.x + w, c.y - h)],
        _ => vec![pos2(c.x - w, c.y), pos2(c.x - w * 0.45, c.y), pos2(c.x, c.y - h), pos2(c.x + w * 0.45, c.y), pos2(c.x + w, c.y)],
    };
    p.add(egui::Shape::line(pts.clone(), s));
    if (1..=6).contains(&k) {
        // the shelves' and bells' lower half (Logic draws them as a diamond / step outline)
        let low: Vec<Pos2> = pts.iter().map(|q| pos2(q.x, c.y + (c.y - q.y))).collect();
        if (2..=5).contains(&k) {
            p.add(egui::Shape::line(low, s));
        }
    }
}

/// The Analyzer's dB range choices (the last reaches +20 dB down to -100 dB).
const ANALYZER_RANGES: [f32; 4] = [60.0, 80.0, 100.0, 120.0];

/// Ctrl+Alt held: Q and centre frequency are adjusted together and a Q glyph follows the pointer.
fn q_glyph_shown(alt: bool, command: bool) -> bool {
    alt && command
}

/// What a display drag changes.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Drag {
    FreqGain,
    Freq,
    FreqQ,
    Gain,
    Q(f32),
    GainQ(f32),
    Slope,
}

#[derive(Clone, Copy, Debug)]
struct DragState {
    band: usize,
    mode: Drag,
    start: Pos2,
    f: f32,
    g: f32,
    q: f32,
}

fn val(params: &[Param], values: &[f32], id: u32) -> f32 {
    params.iter().position(|p| p.id == id).map(|i| values[i]).unwrap_or(0.0)
}

/// Every how many scale labels one is drawn, for labels `gap` points apart in `font`-point type.
fn label_stride(gap: f32, font: f32) -> usize {
    ((font * 1.15) / gap.max(0.1)).ceil().max(1.0) as usize
}

/// The pointer over a display zone (Logic's: two arrows on a band's lines, four where they
/// meet, the hand inside a band, closed while dragging it; the Q glyph's crosshair).
fn cursor_for(m: Drag, dragging: bool) -> CursorIcon {
    match m {
        Drag::Q(_) | Drag::Freq => CursorIcon::ResizeHorizontal,
        Drag::Gain | Drag::Slope => CursorIcon::ResizeVertical,
        Drag::GainQ(_) => CursorIcon::Move,
        Drag::FreqGain if dragging => CursorIcon::Grabbing,
        Drag::FreqGain => CursorIcon::Grab,
        Drag::FreqQ => CursorIcon::Crosshair,
    }
}

/// A display drag's parameter changes: band `d.band` dragged by `dv` points from where it began.
fn drag_edits(geo: &Geo, scale: (f32, bool), d: DragState, dv: egui::Vec2) -> Vec<(u32, f32)> {
    let b = 4 * d.band as u32;
    let px_oct = geo.disp.width() / (1000f32.log2());
    let freq = (d.f * 2f32.powf(dv.x / px_oct)).clamp(20.0, 20000.0);
    let gain = (y_gain(geo, gain_y(geo, d.g, scale) + dv.y, scale)).clamp(-24.0, 24.0);
    let qmul = |s: f32| 2f32.powf(-dv.x * s / 40.0);
    let cut = d.band == 0 || d.band == 7;
    match d.mode {
        Drag::FreqGain if cut => vec![(b + 1, freq)],
        Drag::FreqGain => vec![(b + 1, freq), (b + 2, gain)],
        Drag::Freq => vec![(b + 1, freq)],
        Drag::FreqQ => vec![(b + 1, freq), (b + 3, (d.q * 2f32.powf(-dv.y / 40.0)).clamp(0.1, 100.0))],
        Drag::Gain => vec![(b + 2, gain)],
        Drag::Q(side) => vec![(b + 3, (d.q * qmul(side)).clamp(0.1, 100.0))],
        Drag::GainQ(side) => vec![(b + 2, gain), (b + 3, (d.q * qmul(side)).clamp(0.1, 100.0))],
        Drag::Slope => vec![(b + 2, (d.g - dv.y / 12.0).round().clamp(1.0, 8.0))],
    }
}

/// The plug-in window's view (its own height); returns the parameter changes.
pub fn view(ui: &mut egui::Ui, params: &[Param], values: &[f32], analyzer: &[f32], slot: (usize, usize), set: &mut Vec<(u32, f32)>) {
    let margin = ui.spacing().window_margin;
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), BODY_H), Sense::hover());
    let body = Rect::from_min_max(pos2(r.min.x - margin.left as f32, r.min.y), pos2(r.max.x + margin.right as f32, r.max.y));
    draw(ui, Geo::new(body), params, values, analyzer, slot, set);
}

/// The same view laid out in `rect` as Logic's Smart Controls EQ (the same drawing and editing).
pub fn view_in(ui: &mut egui::Ui, rect: Rect, params: &[Param], values: &[f32], analyzer: &[f32], slot: (usize, usize), set: &mut Vec<(u32, f32)>) {
    // (the pane round the scaled graphic in its darkest blue)
    ui.painter().with_clip_rect(rect).rect_filled(rect, 0.0, Color32::from_rgb(12, 20, 31));
    draw(ui, Geo::compact(rect), params, values, analyzer, slot, set);
}

/// The Smart Controls pane height (with its `header`) at which the EQ is at `scale`.
pub fn sc_pane_height(scale: f32, header: f32) -> f32 {
    header + SC_EQ_SIZE.y * scale
}

fn draw(ui: &mut egui::Ui, geo: Geo, params: &[Param], values: &[f32], analyzer: &[f32], slot: (usize, usize), set: &mut Vec<(u32, f32)>) {
    let g = |id| val(params, values, id);
    let body = geo.body;
    let fs = |s: f32| look::regular(geo.font(s));
    let p = ui.painter().with_clip_rect(body);
    // the blue-grey body: lighter around the display, dark under it
    let mut mesh = egui::Mesh::default();
    let stops = [(0.0, Color32::from_rgb(20, 31, 45)), (0.45, Color32::from_rgb(30, 44, 63)), (0.72, Color32::from_rgb(22, 33, 48)), (1.0, Color32::from_rgb(10, 17, 27))];
    for w in stops.windows(2) {
        let (a, b) = (w[0], w[1]);
        let rr = Rect::from_min_max(pos2(body.min.x, body.min.y + a.0 * body.height()), pos2(body.max.x, body.min.y + b.0 * body.height()));
        let i = mesh.vertices.len() as u32;
        mesh.colored_vertex(rr.left_top(), a.1);
        mesh.colored_vertex(rr.right_top(), a.1);
        mesh.colored_vertex(rr.right_bottom(), b.1);
        mesh.colored_vertex(rr.left_bottom(), b.1);
        mesh.add_triangle(i, i + 1, i + 2);
        mesh.add_triangle(i, i + 2, i + 3);
    }
    p.add(mesh);
    let disp = geo.disp;
    let scale = eq_scale(g(SCALE_MODE) as usize, g(SCALE_OFFSET));
    let id = egui::Id::unique(("chan-eq", slot));
    // the grid: decades and their steps, the scale lines
    let grid = Color32::from_rgb(41, 55, 76);
    for dec in [10.0f32, 100.0, 1000.0, 10000.0] {
        for m in 1..10 {
            let f = dec * m as f32;
            if (20.0..=20000.0).contains(&f) {
                let x = geo.x(f);
                p.line_segment([pos2(x, disp.min.y - 8.0), pos2(x, disp.max.y + 8.0)], Stroke::new(if m == 1 { 1.0 } else { 0.6 }, grid));
            }
        }
    }
    for i in 0..=12 {
        let y = disp.min.y + disp.height() * i as f32 / 12.0;
        p.line_segment([pos2(disp.min.x, y), pos2(disp.max.x, y)], Stroke::new(0.6, grid));
    }
    let zero = gain_y(&geo, 0.0, scale);
    p.line_segment([pos2(disp.min.x, zero), pos2(disp.max.x, zero)], Stroke::new(1.2, Color32::from_rgb(117, 124, 133)));
    let lab = Color32::from_rgb(140, 152, 168);
    for f in [20.0, 30.0, 40.0, 50.0, 60.0, 80.0, 100.0, 200.0, 300.0, 400.0, 500.0, 800.0, 1000.0, 2000.0, 3000.0, 4000.0, 6000.0, 8000.0, 10000.0, 20000.0] {
        let t = if f >= 1000.0 { format!("{}k", f / 1000.0) } else { format!("{f}") };
        p.text(pos2(geo.x(f), zero + 3.0 * geo.s), Align2::CENTER_TOP, t, fs(11.0), lab);
    }
    // left: the analyzer scale (top and range); right: the EQ scale
    let analyzer_on = g(ANALYZER) >= 0.5;
    let top = g(ANALYZER_TOP);
    let range = g(ANALYZER_RANGE).clamp(60.0, 120.0);
    // (a short display shows every second or third label so they don't run into each other)
    let lstride = label_stride(disp.height() / 12.0, geo.font(11.0));
    let rstride = label_stride(disp.height() / 6.0, geo.font(11.0));
    for i in 0..=12 {
        let y = disp.min.y + disp.height() * i as f32 / 12.0;
        if i % lstride != 0 && !(i == 12 && geo.compact) {
            continue;
        }
        if !analyzer_on {
            // Analyzer off: the left scale shows the filter curve's dB values, like the right one
            if i % 2 == 0 {
                let gdb = scale.0 - scale.0 * (i / 2) as f32 / 3.0;
                p.text(pos2(geo.scale_x[0], gain_y(&geo, gdb, scale)), Align2::CENTER_CENTER, format!("{:.0}", gdb.abs()), fs(11.0), lab);
            }
            continue;
        }
        // (Logic's left scale counts down from the analyzer's top: 0, 5 … 60)
        let v = range * i as f32 / 12.0 - top;
        let v = if v.abs() < 0.5 { 0.0 } else { v };
        p.text(pos2(geo.scale_x[0], y), Align2::CENTER_CENTER, format!("{v:.0}"), fs(11.0), if analyzer_on { lab } else { lab.gamma_multiply(0.5) });
    }
    let (half, warped) = scale;
    for i in (0..=6).filter(|i| i % rstride == 0 || *i == 6) {
        let gdb = half - half * i as f32 / 3.0;
        let y = gain_y(&geo, gdb, scale);
        p.text(pos2(geo.scale_x[1], y), Align2::CENTER_CENTER, format!("{:.0}", gdb.abs()), fs(11.0), lab);
    }
    let _ = warped;
    let (plus_dy, minus_dy) = geo.marks;
    for (x, sym) in [(geo.scale_x[0], "+"), (geo.scale_x[1], "+")] {
        p.text(pos2(x, disp.min.y - plus_dy), Align2::CENTER_CENTER, sym, fs(14.0), lab);
        p.text(pos2(x, disp.max.y + minus_dy), Align2::CENTER_CENTER, "−", fs(14.0), lab);
    }
    // the scales: drag vertically to offset; right-click for their options
    let left_r = Rect::from_min_max(pos2(body.min.x + 2.0, disp.min.y - 20.0), pos2(disp.min.x - 2.0, disp.max.y + 16.0));
    let right_r = Rect::from_min_max(pos2(disp.max.x + 4.0, disp.min.y - 20.0), pos2(geo.scale_x[1] + 14.0, disp.max.y + 16.0));
    let lresp = ui.interact(left_r, id.with("lscale"), Sense::click_and_drag()).on_hover_cursor(CursorIcon::ResizeVertical);
    let rresp = ui.interact(right_r, id.with("rscale"), Sense::click_and_drag()).on_hover_cursor(CursorIcon::ResizeVertical);
    if lresp.dragged() {
        let dy = lresp.drag_delta().y;
        if analyzer_on {
            set.push((ANALYZER_TOP, (top + dy * 0.25).clamp(-80.0, 20.0)));
        } else {
            set.push((SCALE_OFFSET, (g(SCALE_OFFSET) - dy * 0.1).clamp(-30.0, 30.0)));
        }
    }
    if rresp.dragged() {
        set.push((SCALE_OFFSET, (g(SCALE_OFFSET) - rresp.drag_delta().y * 0.1).clamp(-30.0, 30.0)));
    }
    lresp.context_menu_fit(|ui| {
        for (i, n) in ["60 dB", "80 dB", "100 dB", "120 dB"].iter().enumerate() {
            // (Logic keeps the range in dB)
            if ui.add(egui::Button::selectable((g(ANALYZER_RANGE) - ANALYZER_RANGES[i]).abs() < 1.0, *n)).clicked() {
                set.push((ANALYZER_RANGE, ANALYZER_RANGES[i]));
                ui.close();
            }
        }
    });
    let scale_menu = |ui: &mut egui::Ui, set: &mut Vec<(u32, f32)>| {
        for (i, n) in SCALE_MODES.iter().enumerate() {
            if ui.add(egui::Button::selectable(g(SCALE_MODE) as usize == i, *n)).clicked() {
                set.push((SCALE_MODE, i as f32));
                set.push((SCALE_OFFSET, 0.0));
                ui.close();
            }
        }
    };
    rresp.context_menu_fit(|ui| scale_menu(ui, set));
    // the analyzer curve (same display, dB-linear, its own top / range)
    if analyzer_on && !analyzer.is_empty() {
        let n = analyzer.len();
        let mut pts = Vec::with_capacity(n + 2);
        for (k, v) in analyzer.iter().enumerate() {
            let f = 20.0 * 1000f32.powf(k as f32 / (n - 1) as f32);
            let t = ((top - v) / range).clamp(0.0, 1.0);
            pts.push(pos2(geo.x(f), disp.min.y + t * disp.height()));
        }
        let fill = Color32::from_rgba_unmultiplied(120, 170, 230, 40);
        for w in pts.windows(2) {
            let quad = vec![w[0], w[1], pos2(w[1].x, disp.max.y), pos2(w[0].x, disp.max.y)];
            p.add(egui::Shape::convex_polygon(quad, fill, Stroke::NONE));
        }
        p.add(egui::Shape::line(pts, Stroke::new(1.0, Color32::from_rgba_unmultiplied(170, 205, 240, 150))));
        ui.ctx().request_repaint();
    }
    // the bands: their curves and the sum
    let mut eq = lg_fx::channel_eq::ChannelEq::new(crate::audio::rate() as f32);
    for (pp, v) in params.iter().zip(values) {
        eq.set(pp.id, *v);
    }
    let band = |k: usize| (g(4 * k as u32) >= 0.5, g(4 * k as u32 + 1), g(4 * k as u32 + 2), g(4 * k as u32 + 3));
    let state_id = id.with("sel");
    let (mut sel, mut drag): (Option<usize>, Option<DragState>) = ui.data(|d| d.get_temp(state_id)).unwrap_or((None, None));
    let pointer = ui.input(|i| i.pointer.hover_pos());
    // the band under the pointer: the selected one inside its area, else the nearest point
    let point_of = |k: usize| -> Pos2 {
        let (_, f, gn, _) = band(k);
        let gy = if k == 0 || k == 7 { eq.band_db(k, f).unwrap_or(-3.0) } else { gn };
        pos2(geo.x(f), gain_y(&geo, gy, scale))
    };
    let in_area = |k: usize, x: f32| {
        let (_, f, _, q) = band(k);
        let (a, b) = area(k, f, q);
        x >= geo.x(a) && x <= geo.x(b)
    };
    let hovered = pointer.filter(|pt| disp.expand(8.0).contains(*pt)).and_then(|pt| {
        if let Some(s) = sel
            && in_area(s, pt.x)
        {
            return Some(s);
        }
        (0..8).filter(|k| (band(*k).0 && in_area(*k, pt.x)) || point_of(*k).distance(pt) < 8.0).min_by(|a, b| point_of(*a).distance(pt).total_cmp(&point_of(*b).distance(pt)))
    });
    let lit = drag.map(|d| d.band).or(hovered).or(sel);
    let steps = 300;
    let mut sum = Vec::with_capacity(steps);
    let vis_master = g(VIS_MASTER) >= 0.5;
    for i in 0..steps {
        let x = disp.min.x + disp.width() * i as f32 / (steps - 1) as f32;
        let f = geo.f(x);
        let mut tot = if vis_master { g(32) } else { 0.0 };
        for k in 0..8 {
            if let Some(d) = eq.band_db(k, f) {
                tot += d;
            }
        }
        sum.push(pos2(x, gain_y(&geo, tot, scale)));
    }
    // the lit band's area: a column in its colour over the display's height (Logic's)
    if let Some(k) = lit {
        let (on, f, _, q) = band(k);
        let (lo, hi) = area(k, f, q);
        let c = color(k, true);
        let col = Rect::from_min_max(pos2(geo.x(lo).max(disp.min.x), disp.min.y), pos2(geo.x(hi).min(disp.max.x), disp.max.y));
        p.rect_filled(col, 0.0, Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), if on { 46 } else { 22 }));
    }
    // the whole EQ's curve, its area to 0 dB filled light steel
    let ribbon = Color32::from_rgba_unmultiplied(140, 157, 173, 190);
    for w in sum.windows(2) {
        if (w[0].y - zero).abs() > 0.3 || (w[1].y - zero).abs() > 0.3 {
            p.add(egui::Shape::convex_polygon(vec![w[0], w[1], pos2(w[1].x, zero), pos2(w[0].x, zero)], ribbon, Stroke::NONE));
        }
    }
    // the lit band's own curve in its colour
    if let Some(k) = lit.filter(|k| band(*k).0) {
        let c = color(k, true);
        let pts: Vec<Pos2> = (0..steps).map(|i| {
            let x = disp.min.x + disp.width() * i as f32 / (steps - 1) as f32;
            pos2(x, gain_y(&geo, eq.band_db(k, geo.f(x)).unwrap_or(0.0), scale))
        }).collect();
        for w in pts.windows(2) {
            if (w[0].y - zero).abs() > 0.3 || (w[1].y - zero).abs() > 0.3 {
                p.add(egui::Shape::convex_polygon(vec![w[0], w[1], pos2(w[1].x, zero), pos2(w[0].x, zero)], Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), 90), Stroke::NONE));
            }
        }
        p.add(egui::Shape::line(pts, Stroke::new(1.2, c)));
    }
    p.add(egui::Shape::line(sum, Stroke::new(1.4, Color32::from_rgb(214, 222, 232))));
    // control points; the selected band's lines
    for k in 0..8 {
        let (on, _, _, _) = band(k);
        if !on && (k == 0 || k == 7) && lit != Some(k) {
            // (the cuts' points show only while they're on)
            continue;
        }
        let c = color(k, on);
        let pt = point_of(k);
        let big = lit == Some(k);
        p.circle_filled(pt, if big { geo.node.1 } else { geo.node.0 }, c.gamma_multiply(if on { 0.55 } else { 0.35 }));
        if big {
            p.circle_stroke(pt, geo.node.1, Stroke::new(1.0, c));
        }
    }
    if let Some(s) = sel {
        let (on, f, _, q) = band(s);
        let c = color(s, on);
        let (a, b) = area(s, f, q);
        for fx in [a, b] {
            if (21.0..19999.0).contains(&fx) {
                p.line_segment([pos2(geo.x(fx), disp.min.y), pos2(geo.x(fx), disp.max.y)], Stroke::new(1.0, c.gamma_multiply(0.8)));
            }
        }
        let pt = point_of(s);
        p.line_segment([pos2(geo.x(a).max(disp.min.x), pt.y), pos2(geo.x(b).min(disp.max.x), pt.y)], Stroke::new(1.0, c.gamma_multiply(0.8)));
    }
    // display interaction
    let dresp = ui.interact(disp.expand(6.0), id.with("disp"), Sense::click_and_drag());
    let mods = ui.input(|i| i.modifiers);
    let mode_at = |k: usize, pt: Pos2, sel: Option<usize>| -> Drag {
        let (_, f, _, q) = band(k);
        let cp = point_of(k);
        let (a, b) = area(k, f, q);
        let near_v = [a, b].iter().map(|fx| geo.x(*fx)).filter(|x| (x - pt.x).abs() < 5.0).map(|x| if x < cp.x { -1.0 } else { 1.0 }).next();
        let near_h = (pt.y - cp.y).abs() < 5.0;
        if mods.alt && mods.command {
            Drag::FreqQ
        } else if cp.distance(pt) < 7.0 {
            if k == 0 || k == 7 { Drag::FreqQ } else { Drag::Freq }
        } else if sel == Some(k) && near_v.is_some() && (k == 0 || k == 7) {
            Drag::Slope
        } else if sel == Some(k) && near_v.is_some() && near_h {
            Drag::GainQ(near_v.unwrap_or(1.0))
        } else if sel == Some(k) && near_v.is_some() {
            Drag::Q(near_v.unwrap_or(1.0))
        } else if sel == Some(k) && near_h && (1..=6).contains(&k) {
            Drag::Gain
        } else {
            Drag::FreqGain
        }
    };
    // the pointer: each zone's (kept for the whole drag, wherever the pointer goes)
    let zone = drag.map(|d| d.mode).or_else(|| hovered.zip(pointer).map(|(k, pt)| mode_at(k, pt, sel)));
    if let Some(m) = zone {
        ui.ctx().set_cursor_icon(cursor_for(m, drag.is_some()));
    }
    if dresp.clicked() {
        sel = hovered;
        // Alt-click: reset the band's gain to 0 dB
        if let Some(k) = hovered
            && mods.alt
            && !mods.command
            && k != 0
            && k != 7
        {
            set.push((4 * k as u32 + 2, 0.0));
        }
    }
    // Ctrl+Alt (Q and centre frequency together): a Q glyph at the pointer
    if let Some(pt) = pointer
        && (q_glyph_shown(mods.alt, mods.command) || drag.is_some_and(|d| d.mode == Drag::FreqQ))
    {
        let c = pt + vec2(14.0, -14.0);
        p.circle(c, 8.0, Color32::from_black_alpha(190), Stroke::new(1.0, Color32::WHITE));
        p.text(c, Align2::CENTER_CENTER, "Q", fs(11.0), Color32::WHITE);
    }
    if dresp.drag_started()
        && let (Some(k), Some(pt)) = (hovered, dresp.interact_pointer_pos())
    {
        let mode = mode_at(k, pt, sel);
        sel = Some(k);
        let (_, f, gn, q) = band(k);
        drag = Some(DragState { band: k, mode, start: pt, f, g: gn, q });
    }
    if let (Some(d), Some(pt)) = (drag, dresp.interact_pointer_pos())
        && dresp.dragged()
    {
        let mut dv = pt - d.start;
        if mods.command && !mods.alt {
            // Command: one axis
            if dv.x.abs() > dv.y.abs() { dv.y = 0.0 } else { dv.x = 0.0 }
        }
        set.extend(drag_edits(&geo, scale, d, dv));
    }
    if dresp.drag_stopped() {
        drag = None;
    }
    // the wheel over the selected band: Q
    if let (Some(s), true) = (sel, dresp.hovered()) {
        let dy = ui.input(|i| i.smooth_scroll_delta.y);
        if dy != 0.0 {
            let q = band(s).3;
            set.push((4 * s as u32 + 3, (q * 2f32.powf(dy / 120.0)).clamp(0.1, 100.0)));
        }
    }
    dresp.context_menu_fit(|ui| {
        ui.menu_button_fit("EQ dB Scale Mode", |ui| scale_menu(ui, set));
        if ui.add(egui::Button::selectable(vis_master, "Visualize Master Gain")).clicked() {
            set.push((VIS_MASTER, if vis_master { 0.0 } else { 1.0 }));
            ui.close();
        }
    });
    ui.data_mut(|d| d.insert_temp(state_id, (sel, drag)));
    // the band buttons (type icons): on / off
    for k in 0..8 {
        let (on, ..) = band(k);
        let c = pos2(geo.col(k), geo.icon_y);
        let r = Rect::from_center_size(c, geo.icon_box);
        let resp = ui.interact(r, id.with(("bandbtn", k)), Sense::click()).on_hover_text(if on { "Turn the band off" } else { "Turn the band on" });
        if lit == Some(k) {
            // (the lit band's button and table column on its colour, as Logic's)
            let lc = color(k, true);
            p.rect_filled(if geo.compact { r } else { r.shrink2(vec2(8.0, 0.0)) }, 3.0 * geo.s, Color32::from_rgba_unmultiplied(lc.r(), lc.g(), lc.b(), 60));
        }
        band_icon(&p, k, c, if resp.hovered() { color(k, true) } else { color(k, on) }, geo.icon);
        if resp.clicked() {
            set.push((4 * k as u32, if on { 0.0 } else { 1.0 }));
        }
    }
    // the fields: Frequency, Gain (Slope), Q under each band
    for k in 0..8 {
        let (on, f, gn, q) = band(k);
        let hot = lit == Some(k);
        let c = if hot { color(k, true) } else { color(k, on) };
        let x = geo.col(k);
        let b = 4 * k as u32;
        let cut = k == 0 || k == 7;
        let rows: [(f32, String, &str, u32); 3] = [
            (geo.rows[0], fmt_freq(f), "Hz", b + 1),
            (geo.rows[1], if cut { format!("{:.0}", gn * 6.0) } else { format!("{gn:.1}") }, if cut { "dB/Oct" } else { "dB" }, b + 2),
            (geo.rows[2], format!("{q:.2}"), "", b + 3),
        ];
        let (cw, rh) = (geo.cell.x, geo.cell.y);
        if hot {
            let lc = color(k, true);
            let cell = Rect::from_center_size(pos2(x, (geo.rows[0] + geo.rows[2]) / 2.0), geo.hot_cell);
            p.rect_filled(cell, 3.0 * geo.s, Color32::from_rgba_unmultiplied(lc.r(), lc.g(), lc.b(), 50));
        }
        for (y, text, unit, pid) in rows {
            let r = Rect::from_center_size(pos2(x, y), vec2(cw, rh));
            field(ui, &p, r, id.with(("field", pid)), &text, unit, c, pid, k, f, gn, q, geo.fk, set);
        }
    }
    // the master Gain slider at the right
    let mx = geo.gain_x;
    let mg = g(32);
    p.line_segment([pos2(mx, disp.min.y), pos2(mx, disp.max.y)], Stroke::new(1.0, lab.gamma_multiply(0.6)));
    for t in [disp.min.y, disp.max.y] {
        p.line_segment([pos2(mx - 13.0, t), pos2(mx - 8.0, t)], Stroke::new(1.0, lab));
        p.line_segment([pos2(mx + 8.0, t), pos2(mx + 13.0, t)], Stroke::new(1.0, lab));
    }
    let ky = disp.center().y - mg / 24.0 * disp.height() / 2.0;
    p.circle_filled(pos2(mx, ky), geo.gain_knob, Color32::from_rgb(40, 58, 82));
    p.circle_stroke(pos2(mx, ky), geo.gain_knob, Stroke::new(1.5 * geo.s, Color32::from_rgb(170, 190, 215)));
    p.circle_filled(pos2(mx, ky), 1.5 * geo.s, Color32::from_rgb(170, 190, 215));
    let gresp = ui.interact(Rect::from_center_size(pos2(mx, disp.center().y), vec2(26.0, disp.height() + 16.0)), id.with("master"), Sense::click_and_drag()).on_hover_cursor(CursorIcon::ResizeVertical);
    if gresp.dragged() {
        set.push((32, (mg - gresp.drag_delta().y / (disp.height() / 2.0) * 24.0).clamp(-24.0, 24.0)));
    }
    let mut smg = mg;
    if crate::finescroll::apply(ui, &gresp, &mut smg, -24.0, 24.0) {
        set.push((32, smg));
    }
    if gresp.double_clicked() || (gresp.clicked() && mods.alt) {
        set.push((32, 0.0));
    }
    p.text(pos2(mx, geo.gain_rows[0]), Align2::CENTER_CENTER, "Gain", fs(13.0), Color32::from_rgb(170, 182, 198));
    p.text(pos2(mx, geo.gain_rows[1]), Align2::CENTER_CENTER, format!("{mg:.1} dB"), fs(12.0), Color32::from_rgb(170, 182, 198));
    // the buttons: Analyzer (PRE / POST), Q-Couple, HQ, Processing
    let y = geo.btn_y;
    let (kx, bh) = (geo.s, geo.btn_h);
    let btn = |i: usize| Rect::from_min_size(pos2(geo.btns[i].0, y - bh / 2.0), vec2(geo.btns[i].1, bh));
    let on_bg = Color32::from_rgb(72, 92, 120);
    let off_bg = Color32::from_rgb(38, 52, 70);
    let txt = Color32::from_rgb(200, 210, 222);
    let ar = btn(0);
    let aresp = ui.interact(ar, id.with("analyzer"), Sense::click());
    p.rect_filled(ar, 4.0 * geo.s, if analyzer_on { on_bg } else { off_bg });
    // (Logic keeps 1 Pre, 2 Post)
    let post = g(ANALYZER_POST) >= 1.5;
    // Logic (ui-plugin-window-channel-eq.png): "Analyzer" 10 pt from the button's left edge, the small
    // POST / PRE right-aligned 5.5 pt from its right edge, its centre 6 pt above the button's; 3.5 pt
    // between them. Both shrink together when the fonts would not fit the button (compact view).
    let pp = if post { "POST" } else { "PRE" };
    let (al, ps) = analyzer_label_sizes(ui, ar.width(), kx, geo.font(13.0), 8.5 * geo.fk);
    let pw = ui.fonts_mut(|f| f.layout_no_wrap("POST".into(), look::regular(ps), txt).size().x);
    p.text(pos2(ar.min.x + 10.0 * kx, ar.center().y), Align2::LEFT_CENTER, "Analyzer", look::regular(al), txt);
    let pc = egui::pos2(ar.max.x - 5.5 * kx - pw / 2.0, ar.center().y - bh * 0.23);
    p.text(pc, Align2::CENTER_CENTER, pp, look::regular(ps), txt);
    let pr = Rect::from_center_size(pc, vec2(pw + 6.0 * kx, bh * 0.5));
    let presp = ui.interact(pr, id.with("prepost"), Sense::click()).on_hover_text("Analyzer Pre / Post EQ");
    if presp.clicked() {
        set.push((ANALYZER_POST, if post { 1.0 } else { 2.0 }));
    } else if aresp.clicked() {
        set.push((ANALYZER, if analyzer_on { 0.0 } else { 1.0 }));
    }
    aresp.context_menu_fit(|ui| {
        ui.label(egui::RichText::new("Analyzer Mode").color(look::text_dim()));
        for (i, n) in ["Peak", "RMS"].iter().enumerate() {
            if ui.add(egui::Button::selectable(g(ANALYZER_MODE) as usize == i, *n)).clicked() {
                set.push((ANALYZER_MODE, i as f32));
                ui.close();
            }
        }
        ui.separator();
        ui.label(egui::RichText::new("Analyzer Resolution").color(look::text_dim()));
        for (i, n) in ["Low (2048 points)", "Medium (4096 points)", "High (8192 points)"].iter().enumerate() {
            if ui.add(egui::Button::selectable(g(ANALYZER_RES) as usize == i, *n)).clicked() {
                set.push((ANALYZER_RES, i as f32));
                ui.close();
            }
        }
    });
    let qr = btn(1);
    let qc = g(Q_COUPLE) >= 0.5;
    let qresp = ui.interact(qr, id.with("qcouple"), Sense::click());
    p.rect_filled(qr, 4.0 * geo.s, if qc { on_bg } else { off_bg });
    p.text(qr.center(), Align2::CENTER_CENTER, "Q-Couple", fs(13.0), txt);
    if qresp.clicked() {
        set.push((Q_COUPLE, if qc { 0.0 } else { 1.0 }));
    }
    qresp.context_menu_fit(|ui| {
        ui.label(egui::RichText::new("Gain-Q Couple Strength").color(look::text_dim()));
        for (i, n) in COUPLINGS.iter().enumerate() {
            if ui.add(egui::Button::selectable(g(Q_STRENGTH) as usize == i, *n)).clicked() {
                set.push((Q_STRENGTH, i as f32));
                ui.close();
            }
        }
    });
    if params.iter().any(|pp| pp.id == HQ) {
        let hr = btn(2);
        // (Logic keeps Oversampling as 1 off, 2 on)
        let hq = g(HQ) >= 1.5;
        let hresp = ui.interact(hr, id.with("hq"), Sense::click()).on_hover_text("HQ: two-times oversampling");
        p.rect_filled(hr, 4.0 * geo.s, if hq { on_bg } else { off_bg });
        p.text(hr.center(), Align2::CENTER_CENTER, "HQ", fs(13.0), txt);
        if hresp.clicked() {
            set.push((HQ, if hq { 1.0 } else { 2.0 }));
        }
    }
    p.text(pos2(geo.proc_label, y), Align2::LEFT_CENTER, "Processing:", fs(13.0), Color32::from_rgb(140, 152, 168));
    let procr = btn(3);
    let procresp = ui.interact(procr, id.with("proc"), Sense::click());
    p.rect_filled(procr, 4.0 * geo.s, Color32::from_rgb(24, 37, 54));
    let pm = (g(PROCESSING) as usize).min(PROCESSINGS.len() - 1);
    p.text(pos2(procr.min.x + 8.0 * kx, y), Align2::LEFT_CENTER, PROCESSINGS[pm], fs(13.0), txt);
    crate::glyphs::paint(&p, Rect::from_center_size(pos2(procr.max.x - 12.0 * kx, y), vec2(10.0, 10.0) * kx), crate::glyphs::ph::CARET_UP_DOWN, 10.0 * geo.fk, txt);
    egui::Popup::menu(&procresp).show_fit(|ui| {
        for (i, n) in PROCESSINGS.iter().enumerate() {
            if ui.add(egui::Button::selectable(pm == i, *n)).clicked() {
                set.push((PROCESSING, i as f32));
                ui.close();
            }
        }
    });
}

/// A value field: drag vertically, double-click to type, Option-click for the default.
#[allow(clippy::too_many_arguments)]
fn field(ui: &mut egui::Ui, p: &egui::Painter, r: Rect, id: egui::Id, text: &str, unit: &str, c: Color32, pid: u32, k: usize, f: f32, g: f32, q: f32, fk: f32, set: &mut Vec<(u32, f32)>) {
    let edit_id = id.with("edit");
    let mut editing: Option<String> = ui.data(|d| d.get_temp(edit_id));
    if let Some(s) = editing.as_mut() {
        let te = ui.put(r, egui::TextEdit::singleline(s).align(egui::Align2::CENTER_CENTER).font(look::regular(13.0 * fk)));
        te.request_focus();
        if te.lost_focus() {
            if let Ok(v) = s.trim().trim_end_matches(unit).trim().parse::<f32>() {
                let v = if pid % 4 == 2 && (k == 0 || k == 7) { (v / 6.0).round() } else { v };
                set.push((pid, v));
            }
            editing = None;
        }
        ui.data_mut(|d| match &editing {
            Some(s) => {
                d.insert_temp(edit_id, s.clone());
            }
            None => d.remove::<String>(edit_id),
        });
        return;
    }
    let resp = ui.interact(r, id, Sense::click_and_drag()).on_hover_cursor(CursorIcon::ResizeVertical);
    let w = p.layout_no_wrap(text.to_string(), look::regular(13.5 * fk), c).size().x;
    let uw = if unit.is_empty() { 0.0 } else { p.layout_no_wrap(unit.to_string(), look::regular(10.0 * fk), c).size().x + 3.0 };
    let x0 = r.center().x - (w + uw) / 2.0;
    p.text(pos2(x0, r.center().y), Align2::LEFT_CENTER, text, look::regular(13.5 * fk), c);
    if !unit.is_empty() {
        p.text(pos2(x0 + w + 3.0, r.center().y + 1.5), Align2::LEFT_CENTER, unit, look::regular(10.0 * fk), c.gamma_multiply(0.85));
    }
    if resp.double_clicked() {
        ui.data_mut(|d| d.insert_temp(edit_id, text.to_string()));
    }
    if resp.dragged() {
        let dy = -resp.drag_delta().y;
        let fine = if ui.input(|i| i.modifiers.shift) { 0.2 } else { 1.0 };
        let v = match pid % 4 {
            1 => (f * 2f32.powf(dy * fine / 60.0)).clamp(20.0, 20000.0),
            2 if k == 0 || k == 7 => (g + dy * fine / 12.0).clamp(0.0, 8.0),
            2 => (g + dy * fine * 0.1).clamp(-24.0, 24.0),
            _ => (q * 2f32.powf(dy * fine / 80.0)).clamp(0.1, 100.0),
        };
        set.push((pid, if pid % 4 == 2 && (k == 0 || k == 7) { v.round() } else { v }));
    }
    let pts = crate::finescroll::points(ui, &resp);
    if pts != 0.0 {
        let dy = pts * 0.2;
        let v = match pid % 4 {
            1 => (f * 2f32.powf(dy / 60.0)).clamp(20.0, 20000.0),
            2 if k == 0 || k == 7 => (g + dy / 12.0).clamp(0.0, 8.0),
            2 => (g + dy * 0.1).clamp(-24.0, 24.0),
            _ => (q * 2f32.powf(dy / 80.0)).clamp(0.1, 100.0),
        };
        set.push((pid, v));
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn analyzer_post_never_overlaps() {
        // compact view: a 69 pt button at 0.7 with 13 pt × 0.53 text (~40 pt) and POST (~18 pt)
        let f = super::analyzer_fits(69.0 * 0.7, 0.7, 40.0, 18.0);
        assert!(10.0 * 0.7 + 40.0 * f + 3.5 * 0.7 + 18.0 * f + 5.5 * 0.7 <= 69.0 * 0.7 + 0.01);
        // full view: Logic's 100 pt button fits both at their own size
        assert_eq!(super::analyzer_fits(100.0, 1.0, 52.0, 23.0), 1.0);
    }

    use super::*;

    #[test]
    fn q_glyph_and_ranges() {
        assert!(q_glyph_shown(true, true) && !q_glyph_shown(true, false));
        assert_eq!(ANALYZER_RANGES[0], 60.0);
        assert_eq!(ANALYZER_RANGES[3] - 20.0, 100.0);
    }

    #[test]
    fn scales_and_areas() {
        let g = Geo::new(Rect::from_min_size(pos2(0.0, 0.0), vec2(1028.0, BODY_H)));
        // Logic's display: 20 Hz at the left edge, 20 kHz at the right, 1 kHz two thirds in
        assert!((g.x(20.0) - 38.0).abs() < 0.1 && (g.x(20000.0) - 941.0).abs() < 0.1);
        assert!((g.f(g.x(1000.0)) - 1000.0).abs() < 0.5);
        let s = eq_scale(1, 0.0);
        assert_eq!(s.0, 15.0);
        assert!((gain_y(&g, 15.0, s) - g.disp.min.y).abs() < 0.1);
        assert!((y_gain(&g, gain_y(&g, -7.0, s), s) + 7.0).abs() < 1e-3);
        let w = eq_scale(3, 0.0);
        assert!((y_gain(&g, gain_y(&g, 12.0, w), w) - 12.0).abs() < 1e-3);
        // higher Q, narrower area; cuts reach the edge
        let (a1, b1) = area(3, 1000.0, 1.0);
        let (a2, b2) = area(3, 1000.0, 4.0);
        assert!(b2 / a2 < b1 / a1);
        assert_eq!(area(0, 100.0, 0.7).0, 20.0);
        // the band columns: Logic's 76 … 903
        assert!((g.col(0) - 76.0).abs() < 0.5 && (g.col(7) - 903.0).abs() < 0.5);
    }

    /// The text rects a compact layout draws (approximate: type size × characters).
    fn label_rects(g: &Geo) -> Vec<(String, Rect)> {
        let mut v = Vec::new();
        let ch = |t: &str, size: f32| t.chars().count() as f32 * size * 0.55;
        for k in 0..8 {
            for (i, y) in g.rows.iter().enumerate() {
                let w = ch("20000 Hz", g.font(13.5));
                v.push((format!("cell {k} {i}"), Rect::from_center_size(pos2(g.col(k), *y), vec2(w.min(g.cell.x), g.font(13.5)))));
            }
            v.push((format!("icon {k}"), Rect::from_center_size(pos2(g.col(k), g.icon_y), g.icon_box)));
        }
        for i in 0..4 {
            v.push((format!("btn {i}"), Rect::from_min_size(pos2(g.btns[i].0, g.btn_y - g.btn_h / 2.0), vec2(g.btns[i].1, g.btn_h))));
        }
        v.push(("gain".into(), Rect::from_center_size(pos2(g.gain_x, g.gain_rows[0]), vec2(ch("Gain", g.font(13.0)), g.font(13.0)))));
        v.push(("gain value".into(), Rect::from_center_size(pos2(g.gain_x, g.gain_rows[1]), vec2(ch("0.0 dB", g.font(12.0)), g.font(12.0)))));
        v
    }

    #[test]
    fn compact_layout_as_smart_controls_eq() {
        // Logic's Smart Controls EQ at its own size (708 × 282 pt): display 24…648 × 31…200,
        // band columns 50…622, table rows 217 / 231 / 246, icons 20 × 10 pt
        let g = Geo::compact(Rect::from_min_size(pos2(0.0, 0.0), SC_EQ_SIZE));
        assert_eq!(g.s, 1.0);
        assert!((g.disp.min.x - 24.0).abs() < 0.1 && (g.disp.max.x - 648.0).abs() < 0.1);
        assert!((g.disp.min.y - 31.0).abs() < 0.1 && (g.disp.max.y - 200.0).abs() < 0.1);
        assert!((g.col(0) - 50.0).abs() < 0.5 && (g.col(7) - 622.0).abs() < 0.5);
        assert_eq!(g.rows, [217.0, 231.0, 246.0]);
        assert!(g.icon.0 * 2.0 <= 20.0 && g.icon.1 * 2.0 <= 10.0 && g.icon_box.x <= 30.0);
        // one scale for everything: a pane twice as big draws it all twice as big, centred
        let r = Rect::from_min_size(pos2(0.0, 0.0), vec2(2000.0, 564.0));
        let b = Geo::compact(r);
        assert_eq!(b.s, 2.0);
        assert!((b.disp.height() - 2.0 * g.disp.height()).abs() < 0.01 && (b.icon.0 - 2.0 * g.icon.0).abs() < 1e-4 && (b.font(13.5) - 2.0 * g.font(13.5)).abs() < 1e-4);
        assert!((b.body.center().x - 1000.0).abs() < 0.01);
        // never below the minimum scale
        let small = Geo::compact(Rect::from_min_size(pos2(0.0, 0.0), vec2(500.0, 100.0)));
        assert_eq!(small.s, SC_EQ_MIN_SCALE);
        assert!(small.disp.height() >= 169.0 * SC_EQ_MIN_SCALE - 0.01);
        assert_eq!(sc_pane_height(SC_EQ_MIN_SCALE, 40.0), 40.0 + 282.0 * 0.7);
    }

    #[test]
    fn compact_labels_never_overlap() {
        for s in [SC_EQ_MIN_SCALE, 0.844, 1.0, 1.6] {
            let g = Geo::compact(Rect::from_min_size(pos2(0.0, 0.0), SC_EQ_SIZE * s));
            let v = label_rects(&g);
            for (i, (a, ra)) in v.iter().enumerate() {
                assert!(g.body.expand(0.5).contains_rect(*ra), "{a} outside at {s}");
                for (b, rb) in &v[i + 1..] {
                    assert!(!ra.intersects(*rb), "{a} and {b} overlap at {s}");
                }
            }
            // the table and the buttons below the display; the icons above it
            assert!(g.rows[0] - g.cell.y / 2.0 > g.disp.max.y && g.icon_y + g.icon_box.y / 2.0 <= g.disp.min.y);
        }
    }

    #[test]
    fn pointers_by_zone() {
        assert_eq!(cursor_for(Drag::FreqGain, false), CursorIcon::Grab);
        assert_eq!(cursor_for(Drag::FreqGain, true), CursorIcon::Grabbing);
        assert_eq!(cursor_for(Drag::Q(1.0), false), CursorIcon::ResizeHorizontal);
        assert_eq!(cursor_for(Drag::Freq, true), CursorIcon::ResizeHorizontal);
        assert_eq!(cursor_for(Drag::Gain, false), CursorIcon::ResizeVertical);
        assert_eq!(cursor_for(Drag::GainQ(-1.0), false), CursorIcon::Move);
        assert_eq!(cursor_for(Drag::FreqQ, false), CursorIcon::Crosshair);
    }

    #[test]
    fn short_displays_thin_their_scale_labels() {
        assert_eq!(label_stride(20.5, 11.0), 1);
        assert_eq!(label_stride(4.2, 9.0), 3);
    }

    #[test]
    fn display_drags() {
        let g = Geo::compact(Rect::from_min_size(pos2(0.0, 0.0), vec2(708.0, 282.0)));
        let sc = eq_scale(1, 0.0);
        let d = |band, mode| DragState { band, mode, start: pos2(0.0, 0.0), f: 1000.0, g: 0.0, q: 1.0 };
        let oct = g.disp.width() / 1000f32.log2();
        // right one octave and up: frequency doubles, gain rises
        let e = drag_edits(&g, sc, d(3, Drag::FreqGain), vec2(oct, -20.0));
        assert_eq!(e[0].0, 13);
        assert!((e[0].1 - 2000.0).abs() < 1.0 && e[1].0 == 14 && e[1].1 > 0.0);
        // a cut's drag moves only its frequency; its vertical line drag steps the slope
        assert_eq!(drag_edits(&g, sc, d(0, Drag::FreqGain), vec2(10.0, 30.0)).len(), 1);
        let s = drag_edits(&g, sc, DragState { g: 2.0, ..d(7, Drag::Slope) }, vec2(0.0, -24.0));
        assert_eq!(s, vec![(30, 4.0)]);
        // the right edge outward widens (Q falls); gain stays within ±24 dB
        let q = drag_edits(&g, sc, d(4, Drag::Q(1.0)), vec2(40.0, 0.0));
        assert!(q[0].0 == 19 && q[0].1 < 1.0);
        let big = drag_edits(&g, sc, d(4, Drag::Gain), vec2(0.0, -2000.0));
        assert_eq!(big[0].1, 24.0);
    }
}

/// The font sizes of the Analyzer button's "Analyzer" and POST labels in a button `w` wide (scale `k`):
/// as given when they fit with Logic's padding (10 pt left, 3.5 pt gap, 5.5 pt right), else both shrunk
/// by the same factor so they never overlap each other or the button's edge.
fn analyzer_label_sizes(ui: &egui::Ui, w: f32, k: f32, big: f32, small: f32) -> (f32, f32) {
    let width = |t: &str, sz: f32| ui.fonts_mut(|f| f.layout_no_wrap(t.into(), look::regular(sz), Color32::WHITE).size().x);
    let f = analyzer_fits(w, k, width("Analyzer", big), width("POST", small));
    (big * f, small * f)
}

/// The Analyzer label layout in pure numbers (for tests): label widths scale linearly with font size.
pub fn analyzer_fits(w: f32, k: f32, label_w: f32, post_w: f32) -> f32 {
    ((w - 19.0 * k) / (label_w + post_w)).min(1.0)
}
