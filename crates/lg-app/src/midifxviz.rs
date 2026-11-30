//! Displays of two MIDI plug-ins: the Note Repeater (the input note as a bright bar, its
//! repeats with heights showing the velocity) and the Randomizer (the box of possible output
//! around the unprocessed input, brightness showing how likely each value is).

use egui::{pos2, vec2, Align2, Color32, Rect, Sense};
use lg_dsp::midifx::modu;

use crate::look;

/// Bar heights (0..1) for the input and each repeat: the velocity falls or rises by the ramp.
pub fn repeat_heights(vel: f32, repeats: usize, ramp_pct: f32) -> Vec<f32> {
    let ramp = ramp_pct / 100.0;
    (0..=repeats).map(|i| (vel * ramp.powi(i as i32)).round().clamp(1.0, 127.0) / 127.0).collect()
}

pub fn note_repeater(ui: &mut egui::Ui, v: &[f32]) {
    let g = |i: usize| v.get(i).copied().unwrap_or(0.0);
    let n = (g(4).round() as usize).clamp(1, 32);
    let h = repeat_heights(100.0, n, g(6));
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 56.0), Sense::hover());
    let p = ui.painter_at(r);
    p.rect_filled(r, 4.0, look::lcd_bg());
    let w = (r.width() - 16.0) / h.len() as f32;
    for (i, hh) in h.iter().enumerate() {
        let bh = (r.height() - 10.0) * hh;
        let x = r.min.x + 8.0 + i as f32 * w;
        let col = if i == 0 { look::lcd_text() } else { look::lcd_text().gamma_multiply(0.45) };
        p.rect_filled(Rect::from_min_max(pos2(x + 1.0, r.max.y - 5.0 - bh), pos2(x + (w - 2.0).max(1.5), r.max.y - 5.0)), 1.0, col);
    }
}

/// How likely an output offset is, relative to the most likely one (0..1): `x` is -1..1 across
/// the range, `weight` -100..100 leans the output low (-) or high (+).
pub fn weight_brightness(weight: f32, x: f32) -> f32 {
    let w = weight / 100.0;
    if w == 0.0 {
        return 1.0;
    }
    let e = 1.0 + w.abs() * 3.0;
    let t = if w > 0.0 { (1.0 - x) / 2.0 } else { (1.0 + x) / 2.0 }; // 0 at the favoured end
    let dens = |b: f32| b.max(0.05).powf(1.0 / e - 1.0);
    (dens(t) / dens(0.0)).clamp(0.0, 1.0)
}

pub fn randomizer(ui: &mut egui::Ui, v: &[f32]) {
    let g = |i: usize| v.get(i).copied().unwrap_or(0.0);
    let (amount, weight, offset) = (g(3).max(0.0), g(4), g(5));
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 48.0), Sense::hover());
    let p = ui.painter_at(r);
    p.rect_filled(r, 4.0, look::lcd_bg());
    // the input sits in the middle; the box spans offset ± amount around it
    let span = (amount + offset.abs()).max(1.0) * 1.2;
    let px = |d: f32| r.center().x + d / span * (r.width() / 2.0 - 8.0);
    let (a, b) = (px(offset - amount), px(offset + amount));
    let steps = 40;
    for i in 0..steps {
        let x0 = a + (b - a) * i as f32 / steps as f32;
        let x1 = a + (b - a) * (i + 1) as f32 / steps as f32;
        let t = -1.0 + 2.0 * (i as f32 + 0.5) / steps as f32;
        p.rect_filled(Rect::from_min_max(pos2(x0, r.min.y + 10.0), pos2(x1 + 0.5, r.max.y - 10.0)), 0.0, look::lcd_text().gamma_multiply(0.15 + 0.85 * weight_brightness(weight, t)));
    }
    p.line_segment([pos2(r.center().x, r.min.y + 4.0), pos2(r.center().x, r.max.y - 4.0)], egui::Stroke::new(1.5, Color32::WHITE));
    p.text(pos2(r.center().x + 4.0, r.min.y + 2.0), Align2::LEFT_TOP, "input", look::regular(8.5), look::lcd_dim());
}

/// Dragging handle `idx` (0 end of Delay, 1 end of Attack, 2 end of Hold, 3 end of Release) to
/// time `t` seconds: the stage before it takes the difference; each stage stays in 0..10 s.
pub fn env_handle_set(d: [f32; 4], idx: usize, t: f32) -> [f32; 4] {
    let mut d = d;
    let before: f32 = d[..idx].iter().sum();
    d[idx] = (t - before).clamp(0.0, 10.0);
    d
}

/// The time span the envelope display covers (steps, so dragging stays steady).
pub fn env_span(total: f32) -> f32 {
    [2.0, 5.0, 10.0, 20.0, 40.0].into_iter().find(|s| total * 1.05 <= *s).unwrap_or(40.0)
}

fn scope(ui: &egui::Ui, r: Rect, key: &str, now: f32) {
    let id = egui::Id::new(("mod-scope", key));
    let mut h: Vec<f32> = ui.data(|d| d.get_temp::<Vec<f32>>(id)).unwrap_or_default();
    h.push(now);
    if h.len() > 120 {
        h.remove(0);
    }
    let p = ui.painter_at(r);
    p.rect_filled(r, 3.0, look::lcd_bg());
    p.line_segment([pos2(r.min.x, r.center().y), pos2(r.max.x, r.center().y)], egui::Stroke::new(0.5, look::lcd_dim()));
    let pts: Vec<egui::Pos2> = h.iter().enumerate().map(|(i, x)| pos2(r.min.x + r.width() * i as f32 / 119.0, r.center().y - x.clamp(-1.0, 1.0) * (r.height() / 2.0 - 2.0))).collect();
    p.add(egui::Shape::line(pts, egui::Stroke::new(1.2, look::lcd_text())));
    ui.data_mut(|d| d.insert_temp(id, h));
}

/// The Modulator: the LFO waveform display (the selected shape) and its oscilloscope (the
/// control signal before scaling), the envelope display with handles for Delay, Attack, Hold
/// and Release, and its oscilloscope.
pub fn modulator(ui: &mut egui::Ui, v: &mut [f32], lfo: f32, env: f32, changed: &mut Option<(&'static str, bool)>) {
    let g = |v: &[f32], i: u32| v.get(i as usize).copied().unwrap_or(0.0);
    // LFO waveform: two cycles of the selected shape
    let (wr, _) = ui.allocate_exact_size(vec2(ui.available_width(), 44.0), Sense::hover());
    let p = ui.painter_at(wr);
    p.rect_filled(wr, 3.0, look::lcd_bg());
    let (shape, sym) = (g(v, modu::WAVE).round() as usize, g(v, modu::SYMMETRY) as f64 / 100.0);
    let pts: Vec<egui::Pos2> = (0..=160).map(|i| {
        let ph = i as f64 / 160.0 * 2.0;
        // (the Random shape: a fixed sample-and-hold look)
        let y = if shape == 3 { (((ph * 8.0).floor() * 12.9898).sin() * 43758.5453).fract() * 2.0 - 1.0 } else { modu::wave(shape, ph, sym) };
        pos2(wr.min.x + wr.width() * i as f32 / 160.0, wr.center().y - y as f32 * (wr.height() / 2.0 - 4.0))
    }).collect();
    p.add(egui::Shape::line(pts, egui::Stroke::new(1.5, look::lcd_text())));
    p.text(wr.left_top() + vec2(4.0, 2.0), Align2::LEFT_TOP, "LFO", look::regular(8.5), look::lcd_dim());
    let (sr, _) = ui.allocate_exact_size(vec2(ui.available_width(), 30.0), Sense::hover());
    scope(ui, sr, "lfo", lfo);
    // envelope display
    let d0 = [g(v, modu::DELAY), g(v, modu::ATTACK), g(v, modu::HOLD), g(v, modu::RELEASE)];
    let span = env_span(d0.iter().sum());
    let (er, _) = ui.allocate_exact_size(vec2(ui.available_width(), 52.0), Sense::hover());
    let p = ui.painter_at(er);
    p.rect_filled(er, 3.0, look::lcd_bg());
    let (x0, bot, top) = (er.min.x + 8.0, er.max.y - 6.0, er.min.y + 6.0);
    let pw = er.width() - 16.0;
    let tx = |t: f32| x0 + t / span * pw;
    let mut ends = [0.0f32; 4];
    let mut acc = 0.0;
    for i in 0..4 {
        acc += d0[i];
        ends[i] = acc;
    }
    let ys = [bot, top, top, bot];
    let mut line = vec![pos2(x0, bot)];
    line.extend((0..4).map(|i| pos2(tx(ends[i]), ys[i])));
    p.add(egui::Shape::line(line, egui::Stroke::new(1.5, look::lcd_text())));
    let mut nd = d0;
    for i in 0..4 {
        let c = pos2(tx(ends[i]), ys[i]);
        let hr = ui.interact(Rect::from_center_size(c, vec2(14.0, 14.0)), egui::Id::new(("mod-env-handle", i)), Sense::drag());
        p.circle_filled(c, if hr.hovered() || hr.dragged() { 5.0 } else { 3.5 }, look::accent());
        if hr.dragged() {
            if let Some(pp) = hr.interact_pointer_pos() {
                nd = env_handle_set(d0, i, (pp.x - x0) / pw * span);
            }
        }
    }
    p.text(er.left_top() + vec2(4.0, 2.0), Align2::LEFT_TOP, "Delay / Attack / Hold / Release", look::regular(8.5), look::lcd_dim());
    if nd != d0 {
        for (id, x) in [modu::DELAY, modu::ATTACK, modu::HOLD, modu::RELEASE].into_iter().zip(nd) {
            if let Some(s) = v.get_mut(id as usize) {
                *s = (x * 100.0).round() / 100.0;
            }
        }
        *changed = Some(("Change MIDI Plug-in Parameter", false));
    }
    let (sr, _) = ui.allocate_exact_size(vec2(ui.available_width(), 30.0), Sense::hover());
    scope(ui, sr, "env", env * 2.0 - 1.0);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn envelope_handles_set_their_stage() {
        let d = [0.5, 1.0, 1.0, 2.0];
        // dragging the end of Attack to 2.0 s makes Attack 1.5 s (Delay stays)
        assert_eq!(env_handle_set(d, 1, 2.0), [0.5, 1.5, 1.0, 2.0]);
        // before the previous stage's end: 0
        assert_eq!(env_handle_set(d, 2, 1.0)[2], 0.0);
        assert_eq!(env_handle_set(d, 0, 99.0)[0], 10.0);
        assert_eq!(env_span(1.0), 2.0);
        assert_eq!(env_span(4.5), 5.0);
        assert_eq!(env_span(6.0), 10.0);
    }

    #[test]
    fn repeats_follow_the_velocity_ramp() {
        let h = repeat_heights(100.0, 3, 50.0);
        assert_eq!(h.len(), 4);
        assert!(h[0] > h[1] && h[1] > h[2] && h[2] > h[3]);
        let up = repeat_heights(50.0, 2, 150.0);
        assert!(up[2] > up[0]);
    }

    #[test]
    fn weight_brightens_the_favoured_end() {
        assert_eq!(weight_brightness(0.0, -1.0), 1.0);
        assert!(weight_brightness(80.0, 1.0) > weight_brightness(80.0, -1.0));
        assert!(weight_brightness(-80.0, -1.0) > weight_brightness(-80.0, 1.0));
        assert!(weight_brightness(100.0, 0.0) < 1.0);
    }
}
