//! The source edit window's zone waveform editor for additive / spectral sources (no sample
//! zones): the resynthesised amplitude envelope over time, the S and E handles (the first and
//! last warp markers: drag to trim start and end), the loop start / end markers (loop start never
//! after loop end; both at one spot make a sustain point), and — with morphing on — the warp
//! markers as light grey lines with numbered handles, light blue guide lines at the sound's
//! attacks between start and end. Dragging a handle moves it (holding one zooms in around it);
//! double-clicking in the display or above it inserts a marker (renumbering the rest);
//! double-clicking a handle deletes it. Setting markers by hand turns Auto Align off.

use std::sync::Arc;

use egui::{pos2, vec2, Align2, Color32, Rect, Sense, Stroke};
use lg_synth::alchemy_zones::{self as az, ZoneDoc};

use crate::alchemyedit::{fr, Ed};
use crate::alchemyrack::{self as rack, Ix};
use crate::look;
use crate::synthui::{rgb, Pane};

const BG: Color32 = rgb(0x0f1822);
const WAVE: Color32 = rgb(0x6c8db6);
const GREY: Color32 = rgb(0x9aa0a8);
const GUIDE: Color32 = rgb(0x3d7fb0);

/// The source's warp markers (additive data first, else spectral) and its length.
pub fn markers(doc: &ZoneDoc, s: usize) -> Option<(Vec<f32>, f32)> {
    let src = &doc.src[s];
    if let Some(d) = src.add.as_ref().filter(|d| !d.is_empty()) {
        return Some((d.markers.clone(), d.duration()));
    }
    src.spec.as_ref().filter(|d| !d.is_empty()).map(|d| (d.markers.clone(), d.duration()))
}

/// Sets the markers on both kinds of data (Add+Spec keeps them together).
pub fn set_markers(doc: &mut ZoneDoc, s: usize, m: Vec<f32>) {
    let src = &mut doc.src[s];
    if let Some(d) = src.add.as_mut() {
        Arc::make_mut(d).markers = m.clone();
    }
    if let Some(d) = src.spec.as_mut() {
        Arc::make_mut(d).markers = m;
    }
}

/// The resynthesised amplitude envelope: `n` levels (0–1) across the data.
pub fn envelope(doc: &ZoneDoc, s: usize, n: usize) -> Vec<f32> {
    let src = &doc.src[s];
    let mut out = vec![0.0f32; n];
    if let Some(d) = src.add.as_ref().filter(|d| !d.is_empty()) {
        let np = lg_synth::alchemy_partials::NP;
        let (mut a, mut q, mut p) = (vec![0.0f32; np], vec![0.0f32; np], vec![0.0f32; np]);
        let dur = d.duration();
        for (i, o) in out.iter_mut().enumerate() {
            d.at(dur * i as f32 / n as f32, &mut a, &mut q, &mut p);
            *o = a.iter().map(|x| x * x).sum::<f32>().sqrt();
        }
    } else if let Some(d) = src.spec.as_ref().filter(|d| !d.is_empty()) {
        for (i, o) in out.iter_mut().enumerate() {
            let c = i * d.cols / n;
            *o = (0..lg_synth::alchemy_spec::BINS).map(|b| lg_synth::alchemy_spec::amp(d.cell(lg_synth::alchemy_spec::Chan::Both, c, b))).sum::<f32>().sqrt();
        }
    }
    let pk = out.iter().cloned().fold(1e-9, f32::max);
    out.iter_mut().for_each(|x| *x /= pk);
    out
}

/// Attacks (rises in the envelope) between start and end: the light blue guide lines.
pub fn guides(env: &[f32]) -> Vec<usize> {
    let mut g = Vec::new();
    for i in 2..env.len() {
        if env[i] - env[i - 2] > 0.25 && g.last().is_none_or(|&l| i > l + 6) {
            g.push(i);
        }
    }
    g
}

/// Inserts a marker at `t`, keeping the order (the rest renumber).
pub fn insert(m: &mut Vec<f32>, t: f32) -> usize {
    let i = m.partition_point(|&x| x < t);
    m.insert(i, t);
    i
}

#[derive(Clone, Copy, Default)]
pub struct WarpUi {
    /// A drag: marker index, or loop start (-2) / end (-1) as negatives; the view before it.
    pub drag: Option<(i32, (f32, f32))>,
}

/// Draws and edits the resynthesised source's display. Returns false when the source has no
/// additive or spectral data.
pub fn editor(p: &mut Pane, ix: &Ix, ed: &mut Ed, doc: &mut ZoneDoc) -> bool {
    let s = ed.src;
    let su = s as u32;
    let Some((mut m, dur)) = markers(doc, s) else { return false };
    let dur = dur.max(1e-3);
    let ruler = fr(p, 244.0, 542.0, 810.0, 16.0);
    let lstrip = fr(p, 244.0, 558.0, 810.0, 8.0);
    let area = fr(p, 244.0, 566.0, 810.0, 198.0);
    let pt = p.ui.painter().clone().with_clip_rect(ruler.union(area));
    pt.rect_filled(ruler.union(lstrip).union(area), 0.0, BG);
    let (v0, v1) = if ed.wf.1 > ed.wf.0 { ed.wf } else { (0.0, 1.0) };
    let tx = |t: f32| area.min.x + (t / dur - v0) / (v1 - v0) * area.width();
    let xt = |x: f32| ((x - area.min.x) / area.width() * (v1 - v0) + v0) * dur;
    // the ruler in seconds
    let vis = dur * (v1 - v0);
    let step = [0.01f32, 0.02, 0.05, 0.1, 0.2, 0.25, 0.5, 1.0, 2.0, 5.0, 10.0].into_iter().find(|q| vis / q <= 10.0).unwrap_or(20.0);
    let mut t = (dur * v0 / step).ceil() * step;
    while t <= dur * v1 + 1e-4 {
        pt.text(pos2(tx(t) + 2.0, ruler.center().y), Align2::LEFT_CENTER, format!("{}", (t * 1000.0).round() / 1000.0), look::regular(9.5), p.skin.text);
        t += step;
    }
    // the resynthesised amplitude envelope, mirrored
    let n = 400;
    let env = envelope(doc, s, n);
    let mid = area.center().y;
    let h = area.height() / 2.0 * 0.95;
    let pts_top: Vec<egui::Pos2> = (0..n).map(|i| pos2(tx(dur * i as f32 / n as f32), mid - env[i] * h)).collect();
    for w in 0..n {
        pt.vline(pts_top[w].x, pts_top[w].y..=(mid + env[w] * h), Stroke::new(1.5, WAVE));
    }
    let (first, last) = (m.first().copied().unwrap_or(0.0), m.last().copied().unwrap_or(dur));
    // outside start…end darker
    let shade = Color32::from_black_alpha(110);
    pt.rect_filled(Rect::from_x_y_ranges(area.min.x..=tx(first), area.y_range()), 0.0, shade);
    pt.rect_filled(Rect::from_x_y_ranges(tx(last)..=area.max.x, area.y_range()), 0.0, shade);
    let morph = rack::g(p, ix, lg_synth::alchemy::MORPH) >= 2.5;
    if morph {
        // light blue guide lines at the attacks between start and end
        for i in guides(&env) {
            let t = dur * i as f32 / n as f32;
            if t > first && t < last {
                pt.vline(tx(t), area.y_range(), Stroke::new(1.0, GUIDE.gamma_multiply(0.6)));
            }
        }
        for (i, &w) in m.iter().enumerate() {
            let x = tx(w);
            pt.vline(x, area.y_range(), Stroke::new(1.0, GREY));
            let hr = Rect::from_center_size(pos2(x, area.min.y + 8.0), vec2(12.0, 12.0));
            pt.rect_filled(hr, 2.0, GREY);
            pt.text(hr.center(), Align2::CENTER_CENTER, format!("{}", i + 1), look::regular(8.0), Color32::BLACK);
        }
    }
    // S and E: the start and end handles
    let sb = rgb(0x3fb6ef);
    for (k, x) in [(0, tx(first)), (1, tx(last))] {
        pt.vline(x, area.y_range(), Stroke::new(1.5, sb));
        let fl = if k == 0 { Rect::from_min_size(pos2(x, area.max.y - 18.0), vec2(16.0, 14.0)) } else { Rect::from_min_size(pos2(x - 16.0, area.max.y - 18.0), vec2(16.0, 14.0)) };
        pt.rect_filled(fl, 2.0, sb.gamma_multiply(0.35));
        pt.text(fl.center(), Align2::CENTER_CENTER, if k == 0 { "S" } else { "E" }, look::regular(9.5), Color32::WHITE);
    }
    // loop start / end (in looping modes)
    let mode = rack::g(p, ix, az::LOOP_MODE + su).round() as u8;
    let looping = matches!(mode, az::L_CONT | az::L_SUSTAIN | az::L_FWDBACK);
    let (ls, le) = (rack::g(p, ix, az::LOOP_START + su) * dur, rack::g(p, ix, az::LOOP_END + su) * dur);
    if looping {
        let lo = rgb(0xd08a3a);
        for (k, t) in [(0, ls), (1, le)] {
            let x = tx(t);
            pt.vline(x, area.y_range(), Stroke::new(1.0, lo.gamma_multiply(0.6)));
            let tri = if k == 0 { vec![pos2(x, lstrip.min.y), pos2(x + 7.0, lstrip.center().y), pos2(x, lstrip.max.y)] } else { vec![pos2(x, lstrip.min.y), pos2(x - 7.0, lstrip.center().y), pos2(x, lstrip.max.y)] };
            pt.add(egui::Shape::convex_polygon(tri, lo, Stroke::NONE));
        }
    }
    // the play position
    if let Some(at) = ed.dpos[s] {
        pt.vline(tx(at), area.y_range(), Stroke::new(1.0, Color32::WHITE));
    }
    let resp = p.ui.interact(ruler.union(lstrip).union(area), egui::Id::unique(("alch-warp", p.t)), Sense::click_and_drag());
    let handle_at = |m: &[f32], pos: egui::Pos2| -> Option<i32> {
        if looping && lstrip.expand(2.0).contains(pos) {
            if (tx(ls) - pos.x).abs() < 7.0 {
                return Some(-2);
            }
            if (tx(le) - pos.x).abs() < 7.0 {
                return Some(-1);
            }
        }
        let near = m.iter().enumerate().filter(|(_, w)| (tx(**w) - pos.x).abs() < 6.0).min_by(|a, b| (tx(*a.1) - pos.x).abs().total_cmp(&(tx(*b.1) - pos.x).abs())).map(|(i, _)| i as i32)?;
        // inner markers by their numbered handles (morphing); S / E anywhere on their line
        let i = near as usize;
        (i == 0 || i + 1 == m.len() || (morph && pos.y < area.min.y + 16.0 && pos.y > area.min.y - 2.0)).then_some(near)
    };
    let mut changed = false;
    if resp.double_clicked()
        && let Some(pos) = resp.interact_pointer_pos()
    {
        match handle_at(&m, pos) {
            Some(i) if i > 0 && (i as usize) + 1 < m.len() => {
                m.remove(i as usize);
                changed = true;
            }
            None if morph => {
                insert(&mut m, xt(pos.x).clamp(first, last));
                changed = true;
            }
            _ => {}
        }
    }
    if resp.drag_started()
        && let Some(pos) = resp.interact_pointer_pos()
        && let Some(h) = handle_at(&m, pos)
    {
        let view = (v0, v1);
        ed.warp.drag = Some((h, view));
        // holding a marker zooms in around it
        let at = xt(pos.x) / dur;
        let sp = ((v1 - v0) / 4.0).max(0.01);
        let lo = (at - sp / 2.0).clamp(0.0, 1.0 - sp);
        ed.wf = (lo, lo + sp);
    }
    if resp.dragged()
        && let (Some((h, _)), Some(pos)) = (ed.warp.drag, resp.interact_pointer_pos())
    {
        let (v0, v1) = if ed.wf.1 > ed.wf.0 { ed.wf } else { (0.0, 1.0) };
        let t = (((pos.x - area.min.x) / area.width() * (v1 - v0) + v0) * dur).clamp(0.0, dur);
        match h {
            // loop start never after loop end (equal: a sustain point)
            -2 => p.put(az::LOOP_START + su, (t.min(le) / dur).clamp(0.0, 1.0)),
            -1 => p.put(az::LOOP_END + su, (t.max(ls) / dur).clamp(0.0, 1.0)),
            i => {
                let i = i as usize;
                let lo = if i > 0 { m[i - 1] } else { 0.0 };
                let hi = m.get(i + 1).copied().unwrap_or(dur);
                m[i] = t.clamp(lo, hi);
                changed = true;
            }
        }
    }
    if resp.drag_stopped()
        && let Some((_, view)) = ed.warp.drag.take()
    {
        ed.wf = view;
    }
    if changed {
        set_markers(doc, s, m);
        // setting warp markers by hand turns Auto Align off
        p.put(lg_synth::alchemy::MORPH + 5, 0.0);
        ed.dirty = true;
    }
    let nv = crate::alchemyedit::scroll(p, ed, fr(p, 244.0, 766.0, 810.0, 9.0), 1, (v0, v1), 1.0, 0.002);
    if nv != (v0, v1) {
        ed.wf = nv;
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn insert_renumbers_and_guides() {
        let mut m = vec![0.0, 0.1, 0.5, 1.0];
        assert_eq!(insert(&mut m, 0.3), 2);
        assert_eq!(m, vec![0.0, 0.1, 0.3, 0.5, 1.0]);
        let env: Vec<f32> = (0..40).map(|i| if i % 20 < 2 { 0.0 } else { 1.0 }).collect();
        assert_eq!(guides(&env).len(), 2);
    }
}
