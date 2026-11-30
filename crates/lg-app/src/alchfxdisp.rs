//! Alchemy's effect displays: the Waveshaper's transfer curve with its draggable start / mid /
//! end handles and bendable lines (Alt-click a line: linear again), and the Convolution Reverb's
//! impulse response with an editable level envelope (click near the line to add a point, drag to
//! move it, double-click to delete it).

use egui::{pos2, vec2, Color32, Rect, Sense, Stroke};
use lg_synth::alchemy_fx as fx;

use crate::alchemyrack::{g, Ix};
use crate::synthui::{rgb, Pane};

const HANDLE: f32 = 5.0;

/// The curve bend (-1..1) that makes the segment a→b pass through `y` at its middle.
pub fn bend_for(a: f32, b: f32, y: f32) -> f32 {
    let (mut lo, mut hi) = (-1.0f32, 1.0f32);
    let at = |c: f32| lg_synth::alchemy_mod::seg(a, b, 0.5, c);
    let rising = at(1.0) > at(-1.0);
    for _ in 0..24 {
        let m = (lo + hi) * 0.5;
        if (at(m) < y) == rising {
            lo = m;
        } else {
            hi = m;
        }
    }
    ((lo + hi) * 0.5).clamp(-1.0, 1.0)
}

fn knob_real(p: &Pane, ix: &Ix, rk: usize, s: usize, ks: &[fx::Ks], i: usize) -> f32 {
    fx::scale(&ks[i], g(p, ix, fx::id(rk, s, 2 + i as u32)))
}

fn put_real(p: &mut Pane, rk: usize, s: usize, ks: &[fx::Ks], i: usize, v: f32) {
    p.put(fx::id(rk, s, 2 + i as u32), fx::unscale(&ks[i], v));
}

/// The Waveshaper's curve display in `r` (pane coordinates).
pub fn waveshaper(p: &mut Pane, ix: &Ix, rk: usize, s: usize, r: Rect) {
    let ks = fx::knobs(17);
    let mut q = [0.0f32; fx::KNOBS];
    for i in 0..ks.len() {
        q[i] = knob_real(p, ix, rk, s, ks, i);
    }
    let bip = q[5] >= 0.5;
    let pt = p.ui.painter().clone();
    pt.rect_filled(r, 3.0, rgb(0x14171b));
    // axes
    let line = Stroke::new(1.0, rgb(0x2c3138));
    pt.line_segment([pos2(r.min.x, r.center().y), pos2(r.max.x, r.center().y)], line);
    if bip {
        pt.line_segment([pos2(r.center().x, r.min.y), pos2(r.center().x, r.max.y)], line);
    }
    // x of u (0..1 of the curve), y of a level (-1..1)
    let xu = |u: f32| r.min.x + u * r.width();
    let yv = |v: f32| r.center().y - v.clamp(-1.0, 1.0) * (r.height() * 0.5 - 4.0);
    let pts: Vec<egui::Pos2> = (0..=96)
        .map(|k| {
            let u = k as f32 / 96.0;
            let x = if bip { u * 2.0 - 1.0 } else { u };
            pos2(xu(u), yv(fx::shaper_curve(&q, bip, x)))
        })
        .collect();
    pt.add(egui::Shape::line(pts, Stroke::new(1.6, rgb(0xd8dade))));
    // the handles: start (left), mid, end (right); unipolar shows the positive half only (u is |x|)
    let hs = [(0.0, q[6], 0usize), (q[7], q[8], 1), (1.0, q[9], 2)];
    let mut busy = false;
    for (u, v, which) in hs {
        let c = pos2(xu(u), yv(v));
        let hr = Rect::from_center_size(c, vec2(HANDLE * 3.0, HANDLE * 3.0));
        let resp = p.ui.interact(hr, egui::Id::unique(("ws-h", p.t, rk, s, which)), Sense::click_and_drag());
        pt.circle_filled(c, HANDLE, if resp.hovered() || resp.dragged() { Color32::WHITE } else { rgb(0xc4c7cc) });
        if resp.dragged() {
            busy = true;
            if let Some(m) = resp.interact_pointer_pos() {
                let nv = ((r.center().y - m.y) / (r.height() * 0.5 - 4.0)).clamp(-1.0, 1.0);
                match which {
                    0 => put_real(p, rk, s, ks, 6, nv),
                    2 => put_real(p, rk, s, ks, 9, nv),
                    _ => {
                        put_real(p, rk, s, ks, 8, nv);
                        let nu = ((m.x - r.min.x) / r.width()).clamp(ks[7].min, ks[7].max);
                        put_real(p, rk, s, ks, 7, nu);
                    }
                }
            }
        }
    }
    // the lines: drag a segment to curve it; Alt-click makes it linear again
    if !busy {
        for seg in 0..2usize {
            let (u0, v0, u1, v1) = if seg == 0 { (0.0, q[6], q[7], q[8]) } else { (q[7], q[8], 1.0, q[9]) };
            let band = Rect::from_min_max(pos2(xu(u0) + HANDLE * 2.0, r.min.y), pos2(xu(u1) - HANDLE * 2.0, r.max.y));
            if band.width() < 4.0 {
                continue;
            }
            let near = p.ui.input(|i| i.pointer.hover_pos()).is_some_and(|m| {
                band.contains(m) && {
                    let t = (m.x - xu(u0)) / (xu(u1) - xu(u0)).max(1.0);
                    let c = if seg == 0 { q[10] } else { q[11] };
                    let yy = yv(lg_synth::alchemy_mod::seg(v0, v1, t, c));
                    (m.y - yy).abs() < 8.0
                }
            });
            let resp = p.ui.interact(band, egui::Id::unique(("ws-l", p.t, rk, s, seg)), Sense::click_and_drag());
            if !near && !resp.dragged() {
                continue;
            }
            let ci = 10 + seg;
            if resp.clicked() && p.ui.input(|i| i.modifiers.alt) {
                put_real(p, rk, s, ks, ci, 0.0);
            } else if resp.dragged() {
                if let Some(m) = resp.interact_pointer_pos() {
                    let y = ((r.center().y - m.y) / (r.height() * 0.5 - 4.0)).clamp(-1.0, 1.0);
                    put_real(p, rk, s, ks, ci, bend_for(v0, v1, y));
                }
            }
        }
    }
}

/// The Convolution Reverb's IR display: the impulse response's shape and its level envelope.
pub fn conv_ir(p: &mut Pane, ix: &Ix, rk: usize, s: usize, r: Rect) {
    let ks = fx::knobs(3);
    let ir = knob_real(p, ix, rk, s, ks, 0) as usize;
    let mut v = [0.5f32; fx::KNOBS];
    for (i, x) in v.iter_mut().enumerate() {
        *x = g(p, ix, fx::id(rk, s, 2 + i as u32));
    }
    let cache_id = egui::Id::new(("alchemy-ir-bins", ir));
    let bins: Vec<f32> = match p.ui.data(|d| d.get_temp::<Vec<f32>>(cache_id)) {
        Some(b) => b,
        None => {
            let b = fx::ir_bins(ir, 128);
            p.ui.data_mut(|d| d.insert_temp(cache_id, b.clone()));
            b
        }
    };
    let pt = p.ui.painter().clone();
    pt.rect_filled(r, 3.0, rgb(0x14171b));
    let yl = |l: f32| r.max.y - 4.0 - l.clamp(0.0, 1.0) * (r.height() - 8.0);
    let mid = r.center().y;
    // the IR, trimmed by Start / End
    let (st, en) = (v[6].clamp(0.0, 1.0), v[7].clamp(0.0, 1.0).max(v[6] + 0.01));
    let env = fx::ir_env_points(&v);
    for (k, b) in bins.iter().enumerate() {
        let t = k as f32 / (bins.len() - 1) as f32;
        let x = r.min.x + t * r.width();
        let inside = t >= st && t <= en;
        let lev = if inside { fx::ir_env_at(&env, (t - st) / (en - st)) } else { 0.0 };
        let h = b * (r.height() * 0.5 - 4.0);
        let col = if inside { rgb(0x6f8fb8) } else { rgb(0x2e3844) };
        pt.line_segment([pos2(x, mid - h), pos2(x, mid + h)], Stroke::new(r.width() / bins.len() as f32, col.gamma_multiply(0.45 + 0.55 * lev)));
    }
    // the envelope line over the trimmed part
    let xs = |u: f32| r.min.x + (st + u * (en - st)) * r.width();
    let line: Vec<egui::Pos2> = env.iter().map(|&(u, l)| pos2(xs(u), yl(l))).collect();
    pt.add(egui::Shape::line(line, Stroke::new(1.5, rgb(0xe8eaee))));
    // handles: drag to move; double-click an interior one deletes it
    let bgr = p.ui.interact(r, egui::Id::unique(("ir-bg", p.t, rk, s)), Sense::click());
    let mut pts = env.clone();
    let n = pts.len();
    let mut changed = false;
    let mut remove = None;
    for k in 0..n {
        let c = pos2(xs(pts[k].0), yl(pts[k].1));
        let hr = Rect::from_center_size(c, vec2(HANDLE * 3.0, HANDLE * 3.0));
        let resp = p.ui.interact(hr, egui::Id::unique(("ir-h", p.t, rk, s, k)), Sense::click_and_drag());
        pt.circle_filled(c, HANDLE, if resp.hovered() || resp.dragged() { Color32::WHITE } else { rgb(0xc4c7cc) });
        if resp.double_clicked() && k > 0 && k < n - 1 {
            remove = Some(k);
        } else if resp.dragged() {
            if let Some(m) = resp.interact_pointer_pos() {
                pts[k].1 = ((r.max.y - 4.0 - m.y) / (r.height() - 8.0)).clamp(0.0, 1.0);
                if k > 0 && k < n - 1 {
                    let lo = pts[k - 1].0 + 0.01;
                    let hi = pts[k + 1].0 - 0.01;
                    pts[k].0 = (((m.x - r.min.x) / r.width() - st) / (en - st)).clamp(lo, hi.max(lo));
                }
                changed = true;
            }
        }
    }
    // click near the line (away from the handles) adds a point (up to three)
    if bgr.clicked() && remove.is_none() && n < 5 {
        if let Some(m) = bgr.interact_pointer_pos() {
            let u = (((m.x - r.min.x) / r.width() - st) / (en - st)).clamp(0.02, 0.98);
            let ly = yl(fx::ir_env_at(&pts, u));
            let far = pts.iter().all(|q| (xs(q.0) - m.x).abs() > HANDLE * 2.0);
            if (m.y - ly).abs() < 10.0 && far {
                let l = ((r.max.y - 4.0 - m.y) / (r.height() - 8.0)).clamp(0.0, 1.0);
                pts.push((u, l));
                pts.sort_by(|a, b| a.0.total_cmp(&b.0));
                changed = true;
            }
        }
    }
    if let Some(k) = remove {
        pts.remove(k);
        changed = true;
    }
    if changed {
        let store = fx::ir_env_store(&pts);
        for (i, x) in store.iter().enumerate() {
            p.put(fx::id(rk, s, 2 + (fx::IR_ENV + i) as u32), *x);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bend_hits_the_target() {
        for (a, b, y) in [(-1.0f32, 1.0, 0.5), (-1.0, 1.0, -0.5), (0.2, -0.6, 0.0)] {
            let c = bend_for(a, b, y);
            let got = lg_synth::alchemy_mod::seg(a, b, 0.5, c);
            assert!((got - y).abs() < 0.02, "{a} {b} {y}: c {c} -> {got}");
        }
        assert!(bend_for(-1.0, 1.0, 0.0).abs() < 0.05, "the straight line is c 0");
    }
}

/// A thin level meter (−60 … 0 dB), the bar red above 0 dB: the main filters' input level.
pub fn meter_bar(p: &Pane, r: Rect, level: f32) {
    let pt = p.ui.painter();
    pt.rect_filled(r, 2.0, rgb(0x14171b));
    if level <= 1e-4 {
        return;
    }
    let frac = ((20.0 * level.log10() + 60.0) / 60.0).clamp(0.0, 1.0);
    let col = if level > 1.0 { rgb(0xe0463e) } else { rgb(0x4aa3d8) };
    pt.rect_filled(Rect::from_min_size(r.min, vec2(r.width() * frac, r.height())), 2.0, col);
}

/// The VA element's waveform display: two cycles of the chosen shape, with Symmetry and Phase
/// as they are now (it follows the knobs as they move).
pub fn va_display(p: &Pane, r: Rect, shape: usize, sym: f32, phase: f32) {
    let pt = p.ui.painter();
    pt.rect_filled(r, 3.0, rgb(0x14171b));
    pt.line_segment([pos2(r.min.x, r.center().y), pos2(r.max.x, r.center().y)], Stroke::new(1.0, rgb(0x2c3138)));
    let one = lg_synth::alchemy_vawaves::cycle(shape, sym, 128);
    let n = r.width() as usize;
    let pts: Vec<egui::Pos2> = (0..n)
        .map(|i| {
            let t = (i as f32 / n as f32 * 2.0 + phase).rem_euclid(1.0);
            let k = t * 128.0;
            let (a, b) = (one[(k as usize) % 128], one[(k as usize + 1) % 128]);
            let y = a + (b - a) * (k - k.floor());
            pos2(r.min.x + i as f32, r.center().y - y * (r.height() * 0.5 - 3.0))
        })
        .collect();
    pt.add(egui::Shape::line(pts, Stroke::new(1.5, rgb(0xd8dade))));
}
