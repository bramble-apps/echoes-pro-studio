//! Alchemy's Spectral edit window (the source edit window's Spectral page), as Logic's: the
//! source's spectral data as an image (time in seconds across, frequency in hertz up, both also
//! read out at the pointer; amplitude in shades of blue from black silence to white), the play
//! position line of the newest voice, warp markers (the first and last set the start and end
//! points); Draw / Mask paint modes; Lasso, Brush and Erase; the Brush pop-up (Blurred Circle,
//! Circle, Horizontal Line, Vertical Line, Transient, Custom: the lasso selection or an image),
//! shown with Brush or Erase; Size (not with a custom brush); Color and the Mode pop-up (Normal /
//! Add / Multiply), shown with Draw and Brush; Shift paints along the vertical axis only, Command
//! along the horizontal; Mono / Stereo views (stereo edits one channel); Linear / Logarithmic
//! resolution (logarithmic by default); Image ▸ Import Image / Import Image to Brush; Clear; the
//! scroll bar with zoom ends. Edits are undo steps (Command-Z); Option-Command-Z shows the plug-in's
//! undo history to go back several steps.

#[allow(unused_imports)]
use crate::menuscroll::{PopupFit as _, ResponseFit as _, UiFit as _};
use std::sync::Arc;

use egui::{pos2, vec2, Align2, Color32, Rect, Sense, Stroke};
use lg_synth::alchemy_spec::{self as sp, Brush, Chan, Op, SpecData};
use lg_synth::alchemy_zones::{self as az, ZoneDoc};

use crate::alchemyedit::{fr, ft, scroll, small_btn, Ed};
use crate::alchemyrack as rack;
use crate::look;
use crate::synthui::{rgb, Pane};

/// The Spectral page's own state.
#[derive(Clone, Default)]
pub struct SpecUi {
    pub mask_mode: bool,
    /// 0 Lasso, 1 Brush, 2 Erase.
    pub tool: u8,
    pub brush: usize,
    /// Size (brush radius in bins, 1–32); 0: not yet set (6).
    pub size: f32,
    /// Color (brush level 0–1); negative: not yet set (100 %).
    pub color: f32,
    pub color_set: bool,
    pub mode: usize,
    pub stereo: bool,
    /// Linear resolution (off: logarithmic, the default).
    pub linear: bool,
    /// Visible time (seconds); zero: all.
    pub view: (f32, f32),
    /// The lasso being drawn and the last selection (column, bin points).
    pub lasso: Vec<(f32, f32)>,
    pub sel: Vec<(f32, f32)>,
    pub custom: Option<Brush>,
    /// A painting drag: the last point, its channel, and where it started (Shift / Command).
    pub last: Option<(f32, f32, Chan)>,
    pub anchor: (f32, f32),
    pub warp: Option<usize>,
    /// Option-Command-Z: the undo history list.
    pub history: bool,
}

impl SpecUi {
    fn size(&self) -> f32 {
        if self.size <= 0.0 { 6.0 } else { self.size }
    }
    fn color(&self) -> f32 {
        if self.color_set { self.color } else { 1.0 }
    }
    /// The brush in use: Custom is the lasso selection or an imported image.
    pub fn brush(&self) -> Option<Brush> {
        if self.brush == 5 { self.custom.clone() } else { Some(Brush::shape(self.brush, self.size())) }
    }
    /// What a stroke does with the current tool and paint mode.
    pub fn op(&self) -> Op {
        match (self.tool, self.mask_mode) {
            (2, false) => Op::Erase,
            (2, true) => Op::Cover,
            (_, true) => Op::Reveal,
            _ => [Op::Normal, Op::Add, Op::Multiply][self.mode.min(2)],
        }
    }
    /// The Brush pop-up shows with Brush or Erase; Color and Mode with Draw and Brush.
    pub fn shows_brush_menu(&self) -> bool {
        self.tool >= 1
    }
    pub fn shows_color(&self) -> bool {
        self.tool == 1 && !self.mask_mode
    }
}

/// Spectral defaults for the source when content is first painted: Spectral on (VA, Additive,
/// Granular, Sampler off), loop Continuous, Speed 100 %.
pub fn defaults(p: &mut Pane, s: u32) {
    p.put(277 + s, 1.0);
    p.put(309 + s, 1.0);
    p.put(293 + s, 0.0);
    p.put(297 + s, 0.0);
    p.put(313 + s, 0.0);
    p.put(az::SAMP_ON + s, 0.0);
    p.put(az::LOOP_MODE + s, 1.0);
    p.put(39 + s, 0.2);
}

fn data(doc: &mut ZoneDoc, s: usize) -> &mut SpecData {
    let d = doc.src[s].spec.get_or_insert_with(|| Arc::new(SpecData::blank(4.0)));
    if d.is_empty() {
        *d = Arc::new(SpecData::blank(4.0));
    }
    Arc::make_mut(d)
}

fn luma(path: &std::path::Path) -> Option<image::ImageBuffer<image::Luma<f32>, Vec<f32>>> {
    image::open(path).ok().map(|i| i.to_luma32f())
}

fn knob(p: &mut Pane, cx: f32, cy: f32, v: &mut f32, lo: f32, hi: f32, enabled: bool, salt: &str) -> bool {
    let r = fr(p, cx - 8.0, cy - 8.0, 16.0, 16.0);
    let resp = p.ui.interact(r, egui::Id::unique(("alch-spec-knob", p.t, salt)), if enabled { Sense::click_and_drag() } else { Sense::hover() });
    let pt = p.ui.painter();
    let c = r.center();
    let rad = r.width() / 2.0;
    pt.circle_filled(c, rad, if enabled { rgb(0x3a3f47) } else { rgb(0x2a2d33) });
    let frac = ((*v - lo) / (hi - lo)).clamp(0.0, 1.0);
    let start = std::f32::consts::PI * (0.5 + 1.0 / 6.0);
    let a = start + std::f32::consts::PI * 5.0 / 3.0 * frac;
    let col = if enabled { Color32::WHITE } else { rgb(0x666a70) };
    pt.line_segment([c, c + vec2(a.cos(), a.sin()) * (rad - 1.0)], Stroke::new(1.5, col));
    if resp.dragged() {
        *v = (*v - resp.drag_delta().y / 120.0 * (hi - lo)).clamp(lo, hi);
        return true;
    }
    if enabled
        && crate::gesture::command_click(&p.ui, &resp)
        && let Some(pp) = resp.interact_pointer_pos()
    {
        *v = crate::gesture::ring_value(c, pp, lo, hi).clamp(lo, hi);
        return true;
    }
    if enabled && crate::finescroll::apply(&p.ui, &resp, v, lo, hi) {
        return true;
    }
    false
}

/// The page below the Main / Additive / Spectral buttons.
pub fn page(p: &mut Pane, ed: &mut Ed, doc: &mut ZoneDoc) {
    let s = ed.src;
    let mut ui = std::mem::take(&mut ed.spec);
    let mut changed = false;
    header(p, &mut ui, doc, s, &mut changed);
    canvas(p, &mut ui, ed, doc, s, &mut changed);
    if ui.history {
        history(p, &mut ui, ed);
    }
    // Option-Command-Z: the undo history (Command-Z alone is the plug-in's undo)
    if p.ui.input(|i| i.modifiers.alt && i.modifiers.command && i.key_pressed(egui::Key::Z)) {
        ui.history = !ui.history;
    }
    if changed {
        ed.dirty = true;
    }
    ed.spec = ui;
}

fn header(p: &mut Pane, ui: &mut SpecUi, doc: &mut ZoneDoc, s: usize, changed: &mut bool) {
    let y = 199.0;
    for (k, n) in ["Draw", "Mask"].iter().enumerate() {
        if small_btn(p, fr(p, 244.0 + k as f32 * 44.0, y, 43.0, 16.0), n, ui.mask_mode == (k == 1), ("spec-pm", k)) && ui.mask_mode != (k == 1) {
            ui.mask_mode = k == 1;
            if let Some(d) = doc.src[s].spec.as_mut() {
                Arc::make_mut(d).set_mask_mode(ui.mask_mode);
                *changed = true;
            }
        }
    }
    for (k, n) in ["Lasso", "Brush", "Erase"].iter().enumerate() {
        if small_btn(p, fr(p, 342.0 + k as f32 * 46.0, y, 45.0, 16.0), n, ui.tool == k as u8, ("spec-tool", k)) {
            ui.tool = k as u8;
        }
    }
    if ui.shows_brush_menu() {
        let r = fr(p, 486.0, y, 104.0, 16.0);
        let resp = rack::field_btn(p, r, sp::BRUSHES[ui.brush], "spec-brush", true);
        egui::Popup::menu(&resp).show_fit(|m| {
            for (k, n) in sp::BRUSHES.iter().enumerate() {
                let ok = k != 5 || ui.custom.is_some();
                if m.add_enabled(ok, egui::Button::selectable(ui.brush == k, *n)).clicked() {
                    ui.brush = k;
                }
            }
        });
    }
    // Size: unavailable with a custom brush
    let custom = ui.brush == 5;
    ft(p, 598.0, y + 8.0, Align2::LEFT_CENTER, "Size", 9.5, if custom { rgb(0x666a70) } else { p.skin.dim });
    let mut sz = ui.size();
    if knob(p, 632.0, y + 8.0, &mut sz, 1.0, 32.0, !custom, "size") {
        ui.size = sz;
    }
    if ui.shows_color() {
        ft(p, 648.0, y + 8.0, Align2::LEFT_CENTER, "Color", 9.5, p.skin.dim);
        let mut c = ui.color();
        if knob(p, 688.0, y + 8.0, &mut c, 0.0, 1.0, true, "color") {
            ui.color = c;
            ui.color_set = true;
        }
        ft(p, 700.0, y + 8.0, Align2::LEFT_CENTER, "Mode", 9.5, p.skin.dim);
        let resp = rack::field_btn(p, fr(p, 728.0, y, 70.0, 16.0), sp::MODES[ui.mode.min(2)], "spec-mode", true);
        egui::Popup::menu(&resp).show_fit(|m| {
            for (k, n) in sp::MODES.iter().enumerate() {
                if m.selectable_label(ui.mode == k, *n).clicked() {
                    ui.mode = k;
                }
            }
        });
    }
    for (k, n) in ["Mono", "Stereo"].iter().enumerate() {
        if small_btn(p, fr(p, 806.0 + k as f32 * 44.0, y, 43.0, 16.0), n, ui.stereo == (k == 1), ("spec-st", k)) {
            ui.stereo = k == 1;
        }
    }
    for (k, n) in ["Lin", "Log"].iter().enumerate() {
        if small_btn(p, fr(p, 898.0 + k as f32 * 30.0, y, 29.0, 16.0), n, ui.linear == (k == 0), ("spec-res", k)) {
            ui.linear = k == 0;
        }
    }
    let resp = rack::field_btn(p, fr(p, 962.0, y, 46.0, 16.0), "Image", "spec-image", true);
    egui::Popup::menu(&resp).show_fit(|m| {
        if m.button("Import Image…").clicked() {
            if let Some(f) = kn_ui::files::FileDialog::new().set_title("Import Image").add_filter("PNG", &["png", "PNG"]).pick_file()
                && let Some(img) = luma(&f)
            {
                let (w, h) = (img.width() as usize, img.height() as usize);
                data(doc, s).import_image(w, h, &|x, y| img.get_pixel(x as u32, y as u32).0[0]);
                defaults(p, s as u32);
                *changed = true;
            }
            m.close();
        }
        if m.button("Import Image to Brush…").clicked() {
            if let Some(f) = kn_ui::files::FileDialog::new().set_title("Import Image to Brush").add_filter("PNG", &["png", "PNG"]).pick_file()
                && let Some(img) = luma(&f)
            {
                ui.custom = Some(Brush::from_image(img.width() as usize, img.height() as usize, &|x, y| img.get_pixel(x as u32, y as u32).0[0]));
                ui.brush = 5;
                if ui.tool == 0 {
                    ui.tool = 1;
                }
            }
            m.close();
        }
    });
    if small_btn(p, fr(p, 1012.0, y, 42.0, 16.0), "Clear", false, "spec-clear") {
        if let Some(d) = doc.src[s].spec.as_mut() {
            Arc::make_mut(d).clear();
        }
        ui.mask_mode = false;
        ui.sel.clear();
        *changed = true;
    }
}

/// The lanes: one (mono) or left over right (stereo).
fn lanes(area: Rect, stereo: bool) -> Vec<(Rect, Chan)> {
    if stereo {
        let h = (area.height() - 4.0) / 2.0;
        vec![(Rect::from_min_size(area.min, vec2(area.width(), h)), Chan::Left), (Rect::from_min_size(pos2(area.min.x, area.min.y + h + 4.0), vec2(area.width(), h)), Chan::Right)]
    } else {
        vec![(area, Chan::Both)]
    }
}

fn canvas(p: &mut Pane, ui: &mut SpecUi, ed: &mut Ed, doc: &mut ZoneDoc, s: usize, changed: &mut bool) {
    let ruler = fr(p, 244.0, 220.0, 810.0, 14.0);
    // Logic's canvas: 381 lines tall
    let area = fr(p, 244.0, 236.0, 810.0, sp::LINES as f32);
    let pt = p.ui.painter().clone();
    pt.rect_filled(area, 0.0, Color32::BLACK);
    let d = doc.src[s].spec.clone().unwrap_or_default();
    let dur = if d.is_empty() { 4.0 } else { d.duration() };
    let (t0, t1) = if ui.view.1 > ui.view.0 && ui.view.1 <= dur + 1e-4 { ui.view } else { (0.0, dur) };
    let span = (t1 - t0).max(1e-4);
    let tx = |t: f32| area.min.x + (t - t0) / span * area.width();
    let xt = |x: f32| t0 + (x - area.min.x) / area.width() * span;
    let log = !ui.linear;
    let lanes = lanes(area, ui.stereo);
    // the image, one texel per screen pixel
    let ppp = p.ui.ctx().pixels_per_point();
    let (w, h) = ((area.width() * ppp / 2.0).max(1.0) as usize, (area.height() * ppp / 2.0).max(1.0) as usize);
    let mut img = egui::ColorImage::new([w, h], vec![Color32::BLACK; w * h]);
    for (lr, ch) in &lanes {
        let y0 = ((lr.min.y - area.min.y) / area.height() * h as f32) as usize;
        let lh = ((lr.height() / area.height()) * h as f32) as usize;
        let bins: Vec<usize> = (0..lh).map(|y| sp::bin_of_hz(sp::hz_of_y(1.0 - (y as f32 + 0.5) / lh as f32, log)).round() as usize).collect();
        for x in 0..w {
            let c = (t0 + (x as f32 + 0.5) / w as f32 * span) / sp::HOP;
            if c < 0.0 || c as usize >= d.cols {
                continue;
            }
            let c = c as usize;
            for (y, &b) in bins.iter().enumerate() {
                let v = d.cell(*ch, c, b);
                let rgbv = sp::color(v);
                let mut col = Color32::from_rgb(rgbv[0], rgbv[1], rgbv[2]);
                if d.mask.is_some() {
                    // Mask mode: covered parts shown as a grey cover
                    let m = d.mask_at(c, b);
                    col = col.gamma_multiply(m).blend(Color32::from_gray(40).gamma_multiply(1.0 - m));
                }
                if let Some(px) = img.pixels.get_mut((y0 + y) * w + x) {
                    *px = col;
                }
            }
        }
    }
    let tid = egui::Id::new("alch-spec-texture");
    let tex = p.ui.ctx().data_mut(|dm| dm.get_temp::<egui::TextureHandle>(tid));
    let tex = match tex {
        Some(mut t) => {
            t.set(img, egui::TextureOptions::LINEAR);
            t
        }
        None => p.ui.ctx().load_texture("alch-spec", img, egui::TextureOptions::LINEAR),
    };
    p.ui.ctx().data_mut(|dm| dm.insert_temp(tid, tex.clone()));
    pt.image(tex.id(), area, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
    // the ruler in seconds and the frequency scale in hertz
    pt.rect_filled(ruler, 0.0, rgb(0x1b1e23));
    let tick = [0.01, 0.02, 0.05, 0.1, 0.2, 0.5, 1.0, 2.0, 5.0, 10.0].into_iter().find(|&q| span / q <= 12.0).unwrap_or(20.0);
    let mut t = (t0 / tick).ceil() * tick;
    while t <= t1 + 1e-6 {
        let x = tx(t);
        pt.line_segment([pos2(x, ruler.max.y - 4.0), pos2(x, ruler.max.y)], Stroke::new(1.0, p.skin.dim));
        pt.text(pos2(x + 2.0, ruler.center().y), Align2::LEFT_CENTER, format!("{t:.2} s"), look::regular(8.5), p.skin.dim);
        t += tick;
    }
    for (lr, ch) in &lanes {
        for hz in [100.0, 200.0, 500.0, 1000.0, 2000.0, 5000.0, 10000.0, 20000.0] {
            let y = lr.max.y - sp::y_of_hz(hz, log) * lr.height();
            if y > lr.min.y + 8.0 && y < lr.max.y - 4.0 {
                pt.line_segment([pos2(lr.min.x, y), pos2(lr.min.x + 5.0, y)], Stroke::new(1.0, rgb(0x8a9099)));
                let txt = if hz >= 1000.0 { format!("{} kHz", hz / 1000.0) } else { format!("{hz} Hz") };
                pt.text(pos2(lr.min.x + 7.0, y), Align2::LEFT_CENTER, txt, look::regular(8.0), rgb(0x8a9099));
            }
        }
        if *ch != Chan::Both {
            pt.text(pos2(lr.max.x - 6.0, lr.min.y + 6.0), Align2::RIGHT_TOP, if *ch == Chan::Left { "L" } else { "R" }, look::regular(9.0), rgb(0x8a9099));
        }
    }
    // the play position of the newest voice
    if let Some(at) = ed.dpos[s]
        && !d.is_empty()
        && (t0..=t1).contains(&at)
    {
        pt.vline(tx(at), area.y_range(), Stroke::new(1.0, Color32::WHITE));
    }
    // warp markers: the first and last are the start and end points
    for (i, &m) in d.markers.iter().enumerate() {
        let x = tx(m);
        if x < area.min.x - 1.0 || x > area.max.x + 1.0 {
            continue;
        }
        pt.vline(x, area.y_range(), Stroke::new(1.0, rgb(0x9aa0a8)));
        let hr = Rect::from_center_size(pos2(x, area.min.y + 7.0), vec2(12.0, 12.0));
        pt.rect_filled(hr, 2.0, rgb(0x9aa0a8));
        pt.text(hr.center(), Align2::CENTER_CENTER, format!("{}", i + 1), look::regular(8.0), Color32::BLACK);
    }
    // the lasso and the selection
    let to_screen = |lr: Rect, (c, b): (f32, f32)| pos2(tx(c * sp::HOP), lr.max.y - sp::y_of_hz(sp::bin_hz(b.max(0.0) as usize), log) * lr.height());
    for poly in [&ui.lasso, &ui.sel] {
        if poly.len() > 1 {
            let lr = lanes[0].0;
            let mut pts: Vec<egui::Pos2> = poly.iter().map(|&q| to_screen(lr, q)).collect();
            pts.push(pts[0]);
            pt.with_clip_rect(area).add(egui::Shape::dashed_line(&pts, Stroke::new(1.0, Color32::WHITE), 4.0, 3.0));
        }
    }
    // pointer: time and frequency readout; painting
    let resp = p.ui.interact(area, egui::Id::unique(("alch-spec-canvas", p.t)), Sense::click_and_drag());
    let hover = resp.hover_pos().or(resp.interact_pointer_pos());
    let cell_at = |pos: egui::Pos2| -> Option<(f32, f32, Chan)> {
        let (lr, ch) = lanes.iter().find(|(r, _)| r.expand(2.0).contains(pos)).copied()?;
        let t = xt(pos.x);
        let hz = sp::hz_of_y((lr.max.y - pos.y) / lr.height(), log);
        Some((t / sp::HOP, sp::bin_of_hz(hz), ch))
    };
    if let Some(pos) = hover
        && area.contains(pos)
        && let Some(lr) = lanes.iter().find(|(r, _)| r.contains(pos))
    {
        let hz = sp::hz_of_y((lr.0.max.y - pos.y) / lr.0.height(), log);
        ft_px(p, ruler.max.x - 4.0, ruler.center().y, &format!("{:.3} s   {:.0} Hz", xt(pos.x).max(0.0), hz));
    }
    let warp_near = |pos: egui::Pos2| d.markers.iter().position(|&m| (tx(m) - pos.x).abs() < 6.0 && pos.y - area.min.y < 14.0);
    if resp.drag_started()
        && let Some(pos) = resp.interact_pointer_pos()
    {
        if let Some(i) = warp_near(pos) {
            ui.warp = Some(i);
        } else if let Some((c, b, ch)) = cell_at(pos) {
            ui.anchor = (c, b);
            if ui.tool == 0 {
                ui.lasso = vec![(c, b)];
            } else if let Some(br) = ui.brush() {
                let dd = data(doc, s);
                dd.ensure(1);
                if ui.mask_mode && dd.mask.is_none() {
                    dd.set_mask_mode(true);
                }
                dd.stamp(ch, c, b, &br, ui.op(), ui.color());
                ui.last = Some((c, b, ch));
                *changed = true;
            }
        }
    }
    if resp.dragged()
        && let Some(pos) = resp.interact_pointer_pos()
    {
        if let Some(i) = ui.warp {
            let dd = data(doc, s);
            let lo = if i > 0 { dd.markers[i - 1] } else { 0.0 };
            let hi = dd.markers.get(i + 1).copied().unwrap_or(dd.duration());
            if let Some(m) = dd.markers.get_mut(i) {
                *m = xt(pos.x).clamp(lo, hi);
                *changed = true;
            }
            // setting warp markers by hand turns Auto Align off
            p.put(lg_synth::alchemy::MORPH + 5, 0.0);
        } else if let Some((mut c, mut b, _)) = cell_at(pos) {
            // Shift: the vertical axis only; Command: the horizontal axis only
            let (shift, cmd) = p.ui.input(|i| (i.modifiers.shift, i.modifiers.command));
            if shift {
                c = ui.anchor.0;
            } else if cmd {
                b = ui.anchor.1;
            }
            if ui.tool == 0 {
                ui.lasso.push((c, b));
            } else if let (Some((lc, lb, ch)), Some(br)) = (ui.last, ui.brush()) {
                data(doc, s).stroke(ch, (lc, lb), (c, b), &br, ui.op(), ui.color());
                ui.last = Some((c, b, ch));
                *changed = true;
            }
        }
    }
    if resp.drag_stopped() {
        if ui.tool == 0 && ui.lasso.len() > 2 {
            let poly = std::mem::take(&mut ui.lasso);
            if let Some(dd) = doc.src[s].spec.clone() {
                let cells = dd.lasso(&poly);
                if ui.mask_mode {
                    // Mask mode: only the selection plays
                    Arc::make_mut(doc.src[s].spec.as_mut().unwrap()).mask_to(&cells);
                    *changed = true;
                } else if let Some(br) = dd.brush_from(Chan::Both, &cells) {
                    // Draw mode: the selection becomes the Custom brush
                    ui.custom = Some(br);
                    ui.brush = 5;
                }
            }
            ui.sel = poly;
        }
        ui.lasso.clear();
        ui.last = None;
        ui.warp = None;
    }
    ui.view = scroll(p, ed, fr(p, 244.0, 244.0 + sp::LINES as f32, 810.0, 8.0), 4, (t0, t1), dur, dur / 100.0);
}

/// The source page's realtime spectrogram: the data squeezed into `r`, the play position line.
pub fn mini(p: &mut Pane, r: Rect, d: Option<&SpecData>, at: Option<f32>, s: usize) {
    let pt = p.ui.painter().clone();
    pt.rect_filled(r, 2.0, Color32::BLACK);
    let Some(d) = d.filter(|d| !d.is_empty()) else {
        pt.text(r.center(), Align2::CENTER_CENTER, "No spectral data", look::regular(8.5), p.skin.dim);
        return;
    };
    let (w, h) = (r.width().max(1.0) as usize, r.height().max(1.0) as usize);
    let mut img = egui::ColorImage::new([w, h], vec![Color32::BLACK; w * h]);
    let bins: Vec<usize> = (0..h).map(|y| sp::bin_of_hz(sp::hz_of_y(1.0 - (y as f32 + 0.5) / h as f32, true)).round() as usize).collect();
    for x in 0..w {
        let c = x * d.cols / w;
        for (y, &b) in bins.iter().enumerate() {
            let v = d.cell(Chan::Both, c, b) * d.mask_at(c, b);
            let q = sp::color(v);
            img.pixels[y * w + x] = Color32::from_rgb(q[0], q[1], q[2]);
        }
    }
    let tid = egui::Id::new(("alch-spec-mini", s));
    let tex = match p.ui.ctx().data_mut(|dm| dm.get_temp::<egui::TextureHandle>(tid)) {
        Some(mut t) => {
            t.set(img, egui::TextureOptions::LINEAR);
            t
        }
        None => p.ui.ctx().load_texture("alch-spec-mini", img, egui::TextureOptions::LINEAR),
    };
    p.ui.ctx().data_mut(|dm| dm.insert_temp(tid, tex.clone()));
    pt.image(tex.id(), r, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
    if let Some(t) = at {
        let x = r.min.x + (t / d.duration()).clamp(0.0, 1.0) * r.width();
        pt.vline(x, r.y_range(), Stroke::new(1.0, Color32::WHITE));
    }
}

fn ft_px(p: &Pane, x: f32, y: f32, s: &str) {
    p.ui.painter().text(pos2(x, y), Align2::RIGHT_CENTER, s, look::regular(8.5), p.skin.text);
}

/// Option-Command-Z: the plug-in's undo steps, newest last; a click goes back to that step.
fn history(p: &mut Pane, ui: &mut SpecUi, ed: &mut Ed) {
    let r = fr(p, 804.0, 236.0, 250.0, 200.0);
    let pt = p.ui.painter().clone();
    pt.rect_filled(r, 4.0, rgb(0x24272d));
    pt.rect_stroke(r, 4.0, Stroke::new(1.0, rgb(0x4a4f58)), egui::StrokeKind::Inside);
    pt.text(r.min + vec2(8.0, 6.0), Align2::LEFT_TOP, "Undo History", look::bold(10.0), p.skin.text);
    let n = ed.history.len();
    let row = 15.0;
    let shown = ((r.height() - 26.0) / row) as usize;
    for (k, name) in ed.history.iter().enumerate().skip(n.saturating_sub(shown)) {
        let i = k - n.saturating_sub(shown);
        let rr = Rect::from_min_size(r.min + vec2(4.0, 22.0 + i as f32 * row), vec2(r.width() - 8.0, row));
        let resp = p.ui.interact(rr, egui::Id::unique(("alch-spec-hist", p.t, k)), Sense::click());
        if k + 1 == n || resp.hovered() {
            pt.rect_filled(rr, 2.0, if k + 1 == n { rgb(0x2f5f9a) } else { rgb(0x33373e) });
        }
        pt.text(rr.left_center() + vec2(4.0, 0.0), Align2::LEFT_CENTER, name, look::regular(9.5), p.skin.text);
        if resp.clicked() {
            // back to row k: undo the steps after it
            p.actions.push(format!("zundo:{}", n - 1 - k));
            ui.history = false;
        }
    }
    if n == 0 {
        pt.text(r.center(), Align2::CENTER_CENTER, "No steps", look::regular(9.5), p.skin.dim);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tools_and_visibility() {
        let mut ui = SpecUi { tool: 1, ..Default::default() };
        assert!(ui.shows_brush_menu() && ui.shows_color());
        assert_eq!(ui.op(), Op::Normal);
        assert_eq!(ui.color(), 1.0);
        ui.mode = 1;
        assert_eq!(ui.op(), Op::Add);
        ui.mask_mode = true;
        assert!(!ui.shows_color());
        assert_eq!(ui.op(), Op::Reveal);
        ui.tool = 2;
        assert_eq!(ui.op(), Op::Cover);
        ui.tool = 0;
        assert!(!ui.shows_brush_menu());
        // Custom without a selection: no brush
        ui.brush = 5;
        assert!(ui.brush().is_none());
        assert!(!ui.linear, "logarithmic by default");
    }
}
