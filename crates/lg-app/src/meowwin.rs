//! Meow's window: a look-alike of the meowizer's 450 x 300 panel. Brushed aqua-to-navy backdrop,
//! three glassy panels (Meow Envelope; Vibrato with Amount, Attack and the Speed box; Porta,
//! Noise, Chorus and the P. Bend box), black knobs with a chrome cap and a yellow value arc
//! (vertical drag only, 100 px = whole range), the cat window and logo plate, and the Polycat
//! bar. The cat is drawn here (three cats, click to switch) and its mouth opens with the
//! loudest voice's level; clicking the logo shows the credits.
//! Right-click the cat (or its corner button) to use your own GIF instead: it plays while Meow sounds.

use egui::epaint::{Mesh, PathShape};
use egui::{pos2, vec2, Align2, Color32, FontId, Pos2, Rect, Sense, Shape, Stroke};
use lg_synth::meow::{self, p};

use crate::app::App;
use crate::menuscroll::ResponseFit as _;
use crate::synthui::{self, rgb, Pane, Skin};

const SKIN: Skin = Skin::new(0x89a9bd, 0x598ca6, 0xffff00);

pub fn window(app: &mut App, ctx: &egui::Context, t: usize) {
    level_to_ui(app, ctx, t);
    synthui::window(app, ctx, t, "Meow", vec2(450.0, 300.0), SKIN, &[], body);
}

/// The same panel in the Smart Controls pane, scaled to fit `area`.
pub fn panel_in(app: &mut App, ui: &egui::Ui, area: Rect, t: usize) {
    level_to_ui(app, ui.ctx(), t);
    synthui::embedded(app, ui, area, t, "Meow", vec2(450.0, 300.0), SKIN, body);
}

/// The loudest voice's level, for the cat's mouth.
fn level_to_ui(app: &App, ctx: &egui::Context, t: usize) {
    let level = app
        .engine
        .lock()
        .ok()
        .and_then(|e| e.units.get(t)?.instrument.as_ref()?.as_any()?.downcast_ref::<meow::Meow>().map(|m| (m.level(), m.gated())))
        .unwrap_or((0.0, false));
    let (level, gated) = level;
    if level > 0.0 {
        ctx.request_repaint();
    }
    if gated {
        ctx.request_repaint();
    }
    ctx.data_mut(|d| d.insert_temp(egui::Id::unique(("meow-level", t)), level));
    ctx.data_mut(|d| d.insert_temp(egui::Id::unique(("meow-gate", t)), gated));
}

fn vgrad(pt: &egui::Painter, r: Rect, top: Color32, bot: Color32) {
    let mut m = Mesh::default();
    m.colored_vertex(r.left_top(), top);
    m.colored_vertex(r.right_top(), top);
    m.colored_vertex(r.right_bottom(), bot);
    m.colored_vertex(r.left_bottom(), bot);
    m.add_triangle(0, 1, 2);
    m.add_triangle(0, 2, 3);
    pt.add(Shape::mesh(m));
}

fn panel(pn: &Pane, x0: f32, y0: f32, x1: f32, y1: f32, top: u32, bot: u32) {
    let pt = pn.painter();
    let r = Rect::from_min_max(pn.o + vec2(x0, y0), pn.o + vec2(x1, y1));
    pt.rect_filled(r.translate(vec2(2.0, 2.0)), 4.0, Color32::from_black_alpha(70));
    vgrad(&pt, r.shrink(1.0), rgb(top), rgb(bot));
    pt.rect_stroke(r, 4.0, Stroke::new(1.0, rgb(bot)), egui::StrokeKind::Inside);
    pt.line_segment([r.left_top() + vec2(3.0, 0.5), r.right_top() + vec2(-3.0, 0.5)], Stroke::new(1.0, Color32::from_white_alpha(110)));
    pt.line_segment([r.left_top() + vec2(0.5, 3.0), r.left_bottom() + vec2(0.5, -3.0)], Stroke::new(1.0, Color32::from_white_alpha(80)));
}

fn label(pn: &Pane, x: f32, y: f32, s: &str, size: f32) {
    let pt = pn.painter();
    let f = FontId::monospace(size);
    pt.text(pn.o + vec2(x + 1.0, y + 1.0), Align2::CENTER_CENTER, s, f.clone(), Color32::from_black_alpha(140));
    pt.text(pn.o + vec2(x, y), Align2::CENTER_CENTER, s, f, Color32::WHITE);
}

/// Vertical drag over `r`: 100 px of travel is the whole range of the knob's own taper.
fn drag(pn: &mut Pane, r: Rect, id: u32) {
    let resp = pn.ui.interact(r, pn.id("meow-drag", id), Sense::drag());
    pn.note(id, r);
    if resp.dragged() {
        let key = pn.id("meow-acc", id);
        let start = if resp.drag_started() { meow::to_norm(id, pn.get(id)) } else { pn.ui.ctx().data(|d| d.get_temp(key)).unwrap_or(meow::to_norm(id, pn.get(id))) };
        let n = (start - resp.drag_delta().y / 100.0).clamp(0.0, 1.0);
        pn.ui.ctx().data_mut(|d| d.insert_temp(key, n));
        let v = meow::from_norm(id, n);
        if (v - pn.get(id)).abs() > 1e-7 {
            pn.put(id, v);
        }
    }
}

fn knob(pn: &mut Pane, cx: f32, cy: f32, id: u32) {
    let c = pn.o + vec2(cx, cy);
    drag(pn, Rect::from_center_size(c, vec2(35.0, 35.0)), id);
    let pt = pn.painter();
    pt.circle_filled(c + vec2(1.0, 1.5), 15.5, Color32::from_black_alpha(90));
    pt.circle_filled(c, 15.0, Color32::BLACK);
    pt.circle_filled(c, 6.5, rgb(0x4f504f));
    pt.circle_filled(c + vec2(-1.2, -1.2), 4.8, rgb(0x9a9c9b));
    pt.circle_filled(c + vec2(-2.0, -2.0), 2.0, rgb(0xfafbfb));
    let n = meow::to_norm(id, pn.get(id));
    if n > 0.001 {
        // from 7:30 (225°) clockwise over the top, 270° in all
        let a0 = 225f32.to_radians();
        let steps = (n * 40.0).ceil().max(2.0) as usize;
        let pts: Vec<Pos2> = (0..=steps)
            .map(|k| {
                let a = a0 - (k as f32 / steps as f32) * n * 270f32.to_radians();
                c + vec2(a.cos(), -a.sin()) * 10.5
            })
            .collect();
        pt.add(Shape::Path(PathShape::line(pts, Stroke::new(5.0, rgb(0xffff00)))));
    }
}

fn text_box(pn: &mut Pane, cx: f32, cy: f32, w: f32, h: f32, id: u32, s: &str) {
    let r = Rect::from_center_size(pn.o + vec2(cx, cy), vec2(w, h));
    drag(pn, r, id);
    let pt = pn.painter();
    pt.rect_filled(r, 1.0, rgb(0x4f4f4f));
    pt.rect_stroke(r, 1.0, Stroke::new(1.0, rgb(0x6a6a6a)), egui::StrokeKind::Inside);
    pt.text(r.center(), Align2::CENTER_CENTER, s, FontId::monospace(if s.len() > 3 { 13.0 } else { 16.0 }), Color32::WHITE);
}

/// The cat: one of three, mouth open by frame (0 closed .. 9 wide).
fn cat(pt: &egui::Painter, r: Rect, set: usize, frame: usize) {
    let (bg, fur, stripe, eye) = match set {
        0 => (rgb(0xd9c7a3), rgb(0xc08a52), rgb(0x7a5230), rgb(0x9bbf4a)),
        1 => (rgb(0x6b5a7a), rgb(0x5c5f66), rgb(0x3f4248), rgb(0xf2d03a)),
        _ => (rgb(0xa4283a), rgb(0x1c1c22), rgb(0x2c2c34), rgb(0xb8e04a)),
    };
    pt.rect_filled(r, 0.0, bg);
    if set == 0 {
        pt.rect_filled(Rect::from_min_max(pos2(r.min.x, r.max.y - 30.0), r.max), 0.0, rgb(0xb59a70));
    } else {
        for k in 0..6 {
            let x = r.min.x + 12.0 + k as f32 * 30.0;
            pt.circle_stroke(pos2(x, r.min.y + 18.0), 9.0, Stroke::new(2.0, bg.gamma_multiply(1.4)));
            pt.circle_stroke(pos2(x + 15.0, r.max.y - 18.0), 9.0, Stroke::new(2.0, bg.gamma_multiply(1.4)));
        }
    }
    let open = frame as f32 / 9.0;
    let c = r.center() + vec2(0.0, 8.0);
    let s = r.height() / 143.0;
    // body and a raised paw
    pt.add(Shape::ellipse_filled(c + vec2(0.0, 52.0) * s, vec2(42.0, 30.0) * s, fur));
    pt.add(Shape::ellipse_filled(c + vec2(46.0, 20.0 - open * 10.0) * s, vec2(9.0, 16.0) * s, fur));
    // ears
    for d in [-1.0f32, 1.0] {
        pt.add(Shape::convex_polygon(vec![c + vec2(d * 40.0, -18.0) * s, c + vec2(d * 34.0, -62.0) * s, c + vec2(d * 10.0, -40.0) * s], fur, Stroke::NONE));
        pt.add(Shape::convex_polygon(vec![c + vec2(d * 33.0, -26.0) * s, c + vec2(d * 31.0, -52.0) * s, c + vec2(d * 17.0, -38.0) * s], rgb(0xe59aa6), Stroke::NONE));
    }
    pt.add(Shape::ellipse_filled(c, vec2(44.0, 38.0) * s, fur));
    if set == 0 {
        for k in [-1.0f32, 0.0, 1.0] {
            pt.line_segment([c + vec2(k * 9.0, -36.0) * s, c + vec2(k * 7.0, -24.0) * s], Stroke::new(3.0 * s, stripe));
        }
    } else {
        for d in [-1.0f32, 1.0] {
            pt.line_segment([c + vec2(d * 40.0, 10.0) * s, c + vec2(d * 52.0, 22.0) * s], Stroke::new(5.0 * s, stripe));
        }
    }
    // eyes squeeze a little as the meow opens
    for d in [-1.0f32, 1.0] {
        let e = c + vec2(d * 17.0, -8.0) * s;
        let h = (9.0 - open * 4.0) * s;
        pt.add(Shape::ellipse_filled(e, vec2(8.0 * s, h), eye));
        pt.add(Shape::ellipse_filled(e, vec2(2.2 * s, h * 0.9), Color32::BLACK));
    }
    let nose = c + vec2(0.0, 6.0) * s;
    pt.add(Shape::convex_polygon(vec![nose + vec2(-4.0, -2.0) * s, nose + vec2(4.0, -2.0) * s, nose + vec2(0.0, 2.5) * s], rgb(0xd77a8a), Stroke::NONE));
    // the mouth: a line when closed, a widening dark oval with a tongue as it opens
    let m = c + vec2(0.0, 13.0 + open * 6.0) * s;
    if frame == 0 {
        pt.line_segment([m + vec2(-6.0, 0.0) * s, m + vec2(6.0, 0.0) * s], Stroke::new(1.5 * s, Color32::BLACK));
    } else {
        let rad = vec2(5.0 + open * 7.0, 1.5 + open * 11.0) * s;
        pt.add(Shape::ellipse_filled(m, rad, rgb(0x2a0e14)));
        if frame > 3 {
            pt.add(Shape::ellipse_filled(m + vec2(0.0, rad.y * 0.5), vec2(rad.x * 0.6, rad.y * 0.4), rgb(0xe06a7a)));
        }
        for d in [-1.0f32, 1.0] {
            pt.add(Shape::convex_polygon(vec![m + vec2(d * rad.x * 0.55, -rad.y * 0.75), m + vec2(d * rad.x * 0.35, -rad.y * 0.75), m + vec2(d * rad.x * 0.45, -rad.y * 0.35)], Color32::WHITE, Stroke::NONE));
        }
    }
    for d in [-1.0f32, 1.0] {
        for k in [-1.0f32, 0.0, 1.0] {
            pt.line_segment([c + vec2(d * 14.0, 8.0 + k * 3.0) * s, c + vec2(d * 54.0, 2.0 + k * 8.0) * s], Stroke::new(1.0, Color32::from_white_alpha(200)));
        }
    }
}

fn body(pn: &mut Pane) {
    let o = pn.o;
    let pt = pn.painter();
    let all = Rect::from_min_size(o, vec2(450.0, 300.0));
    pt.rect_filled(all, 0.0, rgb(0x89a9bd));
    vgrad(&pt, Rect::from_min_max(all.min, pos2(all.max.x, all.center().y)), rgb(0x7fbfc9), rgb(0x598ca6));
    vgrad(&pt, Rect::from_min_max(pos2(all.min.x, all.center().y), all.max), rgb(0x598ca6), rgb(0x142952));
    for k in 0..75 {
        // brushed streaks
        let y = o.y + 2.0 + k as f32 * 4.0;
        let a = ((k * 37) % 11) as u8 * 2 + 4;
        pt.line_segment([pos2(o.x + ((k * 53) % 40) as f32, y), pos2(o.x + 450.0 - ((k * 29) % 60) as f32, y)], Stroke::new(1.0, Color32::from_white_alpha(a)));
    }
    panel(pn, 227.0, 12.0, 432.0, 75.0, 0x89b0b6, 0x529caf);
    panel(pn, 227.0, 86.0, 432.0, 161.0, 0x8ec2cf, 0x3e698c);
    panel(pn, 227.0, 172.0, 432.0, 234.0, 0x5999b5, 0x223f5b);
    // cat window
    let frame_r = Rect::from_min_max(o + vec2(16.0, 12.0), o + vec2(206.0, 174.0));
    vgrad(&pt, frame_r, rgb(0x3e9ead), rgb(0x25406c));
    pt.line_segment([frame_r.left_top(), frame_r.right_top()], Stroke::new(2.0, Color32::from_black_alpha(110)));
    pt.line_segment([frame_r.left_top(), frame_r.left_bottom()], Stroke::new(2.0, Color32::from_black_alpha(110)));
    let photo = frame_r.shrink(10.0);
    let set_id = pn.id("meow-cat", 0);
    let credits_id = pn.id("meow-credits", 0);
    let ctx = pn.ui.ctx().clone();
    let mut set: usize = ctx.data(|d| d.get_temp(set_id)).unwrap_or(0);
    let mut credits: bool = ctx.data(|d| d.get_temp(credits_id)).unwrap_or(false);
    let resp = pn.ui.interact(photo, pn.id("meow-photo", 0), Sense::click());
    let using_gif = catgif::active();
    if resp.clicked() && !using_gif {
        set = (set + 1) % 3;
    }
    resp.context_menu_fit(|ui| {
        if ui.button("Choose Cat GIF\u{2026}").clicked() {
            catgif::choose();
            ui.close();
        }
        if ui.add_enabled(using_gif, egui::Button::new("Use Drawn Cat")).clicked() {
            catgif::use_drawn();
            ui.close();
        }
    });
    let level: f32 = ctx.data(|d| d.get_temp(egui::Id::unique(("meow-level", pn.t)))).unwrap_or(0.0);
    let gated: bool = ctx.data(|d| d.get_temp(egui::Id::unique(("meow-gate", pn.t)))).unwrap_or(false);
    if !(using_gif && catgif::paint(&ctx, &pt.with_clip_rect(photo), photo, pn.t, gated)) {
        let frame = ((level * 9.0).floor() as i32).clamp(0, 9) as usize;
        cat(&pt.with_clip_rect(photo), photo, set, frame);
    }
    // the small "Choose Cat GIF" button in the cat window's corner
    let btn = Rect::from_min_size(pos2(frame_r.max.x - 11.0, frame_r.min.y + 1.0), vec2(10.0, 10.0));
    let b = pn.ui.interact(btn, pn.id("meow-gif-btn", 0), Sense::click()).on_hover_text("Choose Cat GIF\u{2026}");
    crate::glyphs::paint(&pt, btn, crate::glyphs::ph::IMAGE, 9.0, Color32::from_white_alpha(if b.hovered() { 255 } else { 150 }));
    if b.clicked() {
        catgif::choose();
    }
    // logo plate
    let logo = Rect::from_min_max(o + vec2(16.0, 193.0), o + vec2(210.0, 287.0));
    pt.rect_filled(logo.translate(vec2(2.0, 3.0)), 4.0, Color32::from_black_alpha(80));
    vgrad(&pt, logo, rgb(0x76b8d4), rgb(0x1e427e));
    if pn.ui.interact(logo, pn.id("meow-logo", 0), Sense::click()).clicked() {
        credits = !credits;
    }
    let big = FontId::monospace(34.0);
    let w_nya = pt.layout_no_wrap("NYA".into(), big.clone(), Color32::WHITE).size().x;
    let w_syn = pt.layout_no_wrap("Synth".into(), big.clone(), Color32::WHITE).size().x;
    let x0 = logo.center().x - (w_nya + w_syn) / 2.0;
    for (dx, col) in [(1.5, Color32::from_black_alpha(160)), (0.0, Color32::TRANSPARENT)] {
        let y = logo.center().y + dx;
        let (a, b) = if dx > 0.0 { (col, col) } else { (rgb(0xffde00), Color32::WHITE) };
        pt.text(pos2(x0 + dx, y), Align2::LEFT_CENTER, "NYA", big.clone(), a);
        pt.text(pos2(x0 + w_nya + dx, y), Align2::LEFT_CENTER, "Synth", big.clone(), b);
    }
    if credits {
        pt.rect_filled(frame_r, 1.0, Color32::from_black_alpha(199));
        let g = pt.layout(
            "Meow: Studio's own meowizer, made from a description of Meowsynth / nyasynth's behaviour (no code or art from either). Cats drawn by Studio.".into(),
            FontId::monospace(11.0),
            Color32::WHITE,
            frame_r.width() - 4.0,
        );
        pt.galley(frame_r.min + vec2(2.0, 2.0), g, Color32::WHITE);
    }
    ctx.data_mut(|d| {
        d.insert_temp(set_id, set);
        d.insert_temp(credits_id, credits);
    });
    // labels
    label(pn, 329.5, 25.0, "MEOW ENVELOPE", 10.0);
    label(pn, 285.0, 98.0, "VIBRATO", 10.0);
    label(pn, 257.2, 114.0, "AMNT", 9.0);
    label(pn, 305.2, 114.0, "ATCK", 9.0);
    label(pn, 380.8, 114.0, "SPEED", 9.0);
    for (x, s) in [(257.2, "PORTA"), (305.2, "NOISE"), (353.5, "CHORUS")] {
        label(pn, x, 185.0, s, 9.0);
    }
    label(pn, 401.2, 185.0, "P. BEND", 7.5);
    // knobs
    for (x, id) in [(257.2, p::ATTACK), (305.2, p::DECAY), (353.2, p::SUSTAIN), (401.2, p::RELEASE)] {
        knob(pn, x, 52.5, id);
    }
    knob(pn, 257.2, 138.8, p::VIB_AMOUNT);
    knob(pn, 305.2, 138.8, p::VIB_ATTACK);
    let rate = meow::RATES.get(pn.geti(p::VIB_RATE)).copied().unwrap_or("1/8");
    text_box(pn, 380.8, 138.8, 64.0, 26.5, p::VIB_RATE, rate);
    for (x, id) in [(257.2, p::PORTAMENTO), (305.2, p::NOISE), (353.5, p::CHORUS)] {
        knob(pn, x, 212.5, id);
    }
    let pb = format!("{}", pn.geti(p::PITCHBEND));
    text_box(pn, 401.2, 212.5, 29.5, 29.5, p::PITCHBEND, &pb);
    // the Polycat bar
    let bar = Rect::from_min_max(o + vec2(226.0, 245.0), o + vec2(432.0, 282.0));
    let on = pn.on(p::POLYCAT);
    if pn.ui.interact(bar, pn.id("meow-poly", 0), Sense::click()).clicked() {
        pn.put(p::POLYCAT, if on { 0.0 } else { 1.0 });
    }
    pn.note(p::POLYCAT, bar);
    let on = pn.on(p::POLYCAT);
    let pt = pn.painter();
    vgrad(&pt, bar.shrink(1.0), rgb(0x808080), rgb(0x383838));
    pt.rect_stroke(bar, 3.0, Stroke::new(1.0, rgb(0xa8a8a8)), egui::StrokeKind::Inside);
    let f = FontId::monospace(22.0);
    pt.text(bar.center() + vec2(0.0, 1.0), Align2::CENTER_CENTER, "POLYCAT", f.clone(), rgb(0x727272));
    pt.text(bar.center(), Align2::CENTER_CENTER, "POLYCAT", f.clone(), rgb(0x464646));
    if on {
        let c = o + vec2(328.8, 263.2);
        pt.rect_filled(Rect::from_center_size(c, vec2(110.0, 30.0)), 6.0, Color32::from_rgba_unmultiplied(255, 252, 230, 30));
        pt.text(c, Align2::CENTER_CENTER, "POLYCAT", f, rgb(0xfffce6));
    }
}

/// Your own cat: a GIF copied to ~/.config/bramble-studio/meow/cat.gif; its mouth opens at each note-on,
/// stays open while the key is held and closes at note-off.
mod catgif {
    use egui::{Color32, Rect, TextureHandle};
    use std::cell::RefCell;
    use std::path::PathBuf;
    use std::time::SystemTime;

    fn dir() -> Option<PathBuf> {
        let base = std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from).or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))?;
        Some(base.join("bramble-studio").join("meow"))
    }
    fn file() -> Option<PathBuf> {
        dir().map(|d| d.join("cat.gif"))
    }
    fn marker() -> Option<PathBuf> {
        dir().map(|d| d.join("use-drawn-cat"))
    }

    /// The GIF is chosen (and not switched back to the drawn cat).
    pub fn active() -> bool {
        file().is_some_and(|f| f.is_file()) && !marker().is_some_and(|m| m.exists())
    }

    pub fn choose() {
        let Some(src) = kn_ui::files::FileDialog::new().set_title("Choose Cat GIF").add_filter("GIF", &["gif", "GIF"]).pick_file() else { return };
        let (Some(d), Some(f)) = (dir(), file()) else { return };
        if std::fs::create_dir_all(&d).is_ok() && std::fs::copy(&src, &f).is_ok() {
            if let Some(m) = marker() {
                let _ = std::fs::remove_file(m);
            }
            CACHE.with(|c| *c.borrow_mut() = None);
        }
    }

    pub fn use_drawn() {
        if let (Some(d), Some(m)) = (dir(), marker()) {
            let _ = std::fs::create_dir_all(d);
            let _ = std::fs::write(m, b"");
        }
    }

    struct Gif {
        stamp: Option<SystemTime>,
        frames: Vec<(TextureHandle, f64)>,
        size: egui::Vec2,
        /// Most open frame and the frame where the mouth is closed again.
        peak: usize,
        close: usize,
    }

    #[derive(Clone, Copy, PartialEq, Debug)]
    enum Phase {
        Rest,
        Open,
        Hold,
        Close,
    }

    /// Per-track mouth: phase, frame shown, time spent on it, last paint time, hold wiggle direction.
    #[derive(Clone, Copy)]
    struct Mouth {
        phase: Phase,
        frame: usize,
        on: f64,
        last: f64,
        dir: i8,
    }

    thread_local! {
        /// The decoded GIF (None inside = failed to decode).
        static CACHE: RefCell<Option<Option<Gif>>> = const { RefCell::new(None) };
        /// Per track: when the current note run started.
        static MOUTH: RefCell<std::collections::HashMap<usize, Mouth>> = RefCell::new(Default::default());
    }

    /// Frame delays (s) -> the frame at `t` seconds into the loop.
    #[cfg(test)]
    pub fn frame_at(delays: &[f64], t: f64) -> usize {
        let total: f64 = delays.iter().sum();
        if delays.is_empty() || total <= 0.0 {
            return 0;
        }
        let mut t = t.rem_euclid(total);
        for (i, d) in delays.iter().enumerate() {
            if t < *d {
                return i;
            }
            t -= d;
        }
        delays.len() - 1
    }

    /// Grey frames (same size) -> each frame's openness: mean absolute difference from frame 0.
    pub fn openness(grey: &[Vec<u8>]) -> Vec<f32> {
        let Some(f0) = grey.first() else { return Vec::new() };
        grey.iter()
            .map(|f| {
                let n = f.len().min(f0.len()).max(1);
                f.iter().zip(f0).map(|(a, b)| (*a as f32 - *b as f32).abs()).sum::<f32>() / n as f32
            })
            .collect()
    }

    /// Openness -> (peak P among the first ~60% of frames, closing end C after P).
    pub fn peak_close(open: &[f32]) -> (usize, usize) {
        let n = open.len();
        if n < 2 {
            return (0, 0);
        }
        let lim = ((n as f32 * 0.6).ceil() as usize).clamp(1, n);
        let mut peak = 0;
        for i in 0..lim {
            if open[i] > open[peak] {
                peak = i;
            }
        }
        let min = open.iter().cloned().fold(f32::MAX, f32::min);
        let thr = min + 0.25 * (open[peak] - min);
        let close = (peak + 1..n).find(|&i| open[i] <= thr).unwrap_or(n - 1);
        (peak, close)
    }

    /// Advances the mouth by `dt` seconds with the key `gated`; frames 0..=peak open, peak..=close close.
    fn step(m: &mut Mouth, delays: &[f64], peak: usize, close: usize, gated: bool, dt: f64) {
        let d = |i: usize| delays.get(i).copied().unwrap_or(0.1).max(0.01);
        // phase changes from the key
        match (m.phase, gated) {
            (Phase::Rest, true) => *m = Mouth { phase: Phase::Open, frame: 0, on: 0.0, ..*m },
            (Phase::Close, true) => {
                // back to opening from the opening frame nearest this one (mirror about the peak)
                let back = peak.saturating_sub(m.frame.saturating_sub(peak)).min(peak);
                *m = Mouth { phase: Phase::Open, frame: back, on: 0.0, ..*m };
            }
            (Phase::Hold, false) => *m = Mouth { phase: Phase::Close, frame: peak, on: 0.0, ..*m },
            _ => {}
        }
        m.on += dt;
        let mut guard = 0;
        while m.on >= d(m.frame) && guard < 256 {
            guard += 1;
            m.on -= d(m.frame);
            match m.phase {
                Phase::Rest => m.on = 0.0,
                Phase::Open => {
                    if m.frame < peak {
                        m.frame += 1;
                    }
                    if m.frame >= peak {
                        m.phase = if gated { Phase::Hold } else { Phase::Close };
                        m.dir = -1;
                    }
                }
                Phase::Hold => {
                    // a little life: ping-pong P-1..P+1
                    let lo = peak.saturating_sub(1);
                    let hi = (peak + 1).min(close);
                    let nf = m.frame as i64 + m.dir as i64;
                    if nf < lo as i64 || nf > hi as i64 {
                        m.dir = -m.dir;
                    }
                    m.frame = (m.frame as i64 + m.dir as i64).clamp(lo as i64, hi as i64) as usize;
                }
                Phase::Close => {
                    if m.frame < close {
                        m.frame += 1;
                    } else {
                        *m = Mouth { phase: Phase::Rest, frame: 0, on: 0.0, ..*m };
                    }
                }
            }
        }
    }

    fn decode(ctx: &egui::Context, path: &std::path::Path) -> Option<Gif> {
        use image::AnimationDecoder;
        let rd = std::io::BufReader::new(std::fs::File::open(path).ok()?);
        let frames = image::codecs::gif::GifDecoder::new(rd).ok()?.into_frames().collect_frames().ok()?;
        let mut out = Vec::new();
        let mut size = egui::Vec2::ZERO;
        let mut grey = Vec::new();
        for (i, fr) in frames.into_iter().enumerate() {
            let (n, d) = fr.delay().numer_denom_ms();
            let mut secs = if d == 0 { 0.0 } else { n as f64 / d as f64 / 1000.0 };
            if secs < 0.02 {
                secs = 0.1; // browsers' rule for 0/1-centisecond delays
            }
            let buf = fr.into_buffer();
            let (w, h) = buf.dimensions();
            size = egui::vec2(w as f32, h as f32);
            // 48x60 grey thumbnail (alpha over white) for the openness analysis
            let (gw, gh) = (48u32, 60u32);
            let mut g = Vec::with_capacity((gw * gh) as usize);
            for y in 0..gh {
                for x in 0..gw {
                    let px = buf.get_pixel((x * w / gw).min(w - 1), (y * h / gh).min(h - 1)).0;
                    let a = px[3] as f32 / 255.0;
                    let l = (px[0] as f32 * 0.299 + px[1] as f32 * 0.587 + px[2] as f32 * 0.114) * a + 255.0 * (1.0 - a);
                    g.push(l as u8);
                }
            }
            grey.push(g);
            let img = egui::ColorImage::from_rgba_unmultiplied([w as usize, h as usize], buf.as_raw());
            out.push((ctx.load_texture(format!("meow-cat-gif-{i}"), img, Default::default()), secs));
        }
        let (peak, close) = peak_close(&openness(&grey));
        (!out.is_empty()).then_some(Gif { stamp: None, frames: out, size, peak, close })
    }

    /// Paints the GIF fitted in `r`; false if there is none (draw the cat instead).
    pub fn paint(ctx: &egui::Context, pt: &egui::Painter, r: Rect, t: usize, gated: bool) -> bool {
        let Some(path) = file() else { return false };
        let stamp = std::fs::metadata(&path).and_then(|m| m.modified()).ok();
        CACHE.with(|c| {
            let mut c = c.borrow_mut();
            if c.as_ref().is_some_and(|g| g.as_ref().is_some_and(|g| g.stamp != stamp)) {
                *c = None;
            }
            if c.is_none() {
                *c = Some(decode(ctx, &path).map(|mut g| {
                    g.stamp = stamp;
                    g
                }));
            }
            let Some(Some(g)) = c.as_ref() else { return false };
            let now = ctx.input(|i| i.time);
            let delays: Vec<f64> = g.frames.iter().map(|f| f.1).collect();
            let idx = MOUTH.with(|s| {
                let mut s = s.borrow_mut();
                let m = s.entry(t).or_insert(Mouth { phase: Phase::Rest, frame: 0, on: 0.0, last: now, dir: -1 });
                let dt = (now - m.last).clamp(0.0, 0.25);
                m.last = now;
                step(m, &delays, g.peak, g.close, gated, dt);
                if m.phase != Phase::Rest {
                    ctx.request_repaint();
                }
                m.frame
            });
            let scale = (r.width() / g.size.x).min(r.height() / g.size.y);
            let dst = Rect::from_center_size(r.center(), g.size * scale);
            let tex = &g.frames[idx.min(g.frames.len() - 1)].0;
            let mut mesh = egui::epaint::RectShape::filled(dst, 6.0, Color32::WHITE);
            mesh = mesh.with_texture(tex.id(), Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)));
            pt.add(mesh);
            true
        })
    }

    #[cfg(test)]
    mod tests {
        #[test]
        fn frames_follow_delays_and_loop() {
            let d = [0.1, 0.2, 0.1];
            assert_eq!(super::frame_at(&d, 0.0), 0);
            assert_eq!(super::frame_at(&d, 0.15), 1);
            assert_eq!(super::frame_at(&d, 0.35), 2);
            assert_eq!(super::frame_at(&d, 0.45), 0);
        }

        #[test]
        fn finds_peak_and_close_on_synthetic_mouth() {
            // 23 frames: closed, opens to frame 8, closed again by 15
            let amt = [0, 1, 2, 3, 4, 5, 6, 7, 8, 7, 6, 5, 4, 2, 1, 0, 0, 0, 1, 0, 0, 0, 0];
            let grey: Vec<Vec<u8>> = amt.iter().map(|&a| vec![100 + a * 10; 16]).collect();
            let o = super::openness(&grey);
            assert_eq!(o[0], 0.0);
            assert_eq!(super::peak_close(&o), (8, 13));
        }

        #[test]
        fn mouth_opens_holds_and_closes() {
            use super::{step, Mouth, Phase};
            let d = [0.05; 12];
            let mut m = Mouth { phase: Phase::Rest, frame: 0, on: 0.0, last: 0.0, dir: -1 };
            step(&mut m, &d, 5, 9, true, 0.0);
            assert_eq!(m.phase, Phase::Open);
            for _ in 0..10 {
                step(&mut m, &d, 5, 9, true, 0.05);
            }
            assert_eq!(m.phase, Phase::Hold);
            assert!((4..=6).contains(&m.frame));
            step(&mut m, &d, 5, 9, false, 0.0);
            assert_eq!((m.phase, m.frame), (Phase::Close, 5));
            for _ in 0..10 {
                step(&mut m, &d, 5, 9, false, 0.05);
            }
            assert_eq!((m.phase, m.frame), (Phase::Rest, 0));
        }
    }
}
