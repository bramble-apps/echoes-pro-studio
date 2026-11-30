//! Sculpture's spread controls and arrowhead sliders as Logic draws them: the Spread Pickup
//! semicircle (dragging it upward separates the pickups; two light blue dots show their pan
//! positions), the ring around the spread controls (two lines show the Key Spread, two dots the
//! Pickup Spread) and the arrowhead sliders for an object's Timbre and VeloSens.

use egui::{pos2, vec2, Align2, Color32, Pos2, Rect, Sense, Stroke};
use lg_synth::sculpture as s;

use crate::synthui::{rgb, Pane};

const DOT: Color32 = rgb(0x8fd8ff);
const LINE: Color32 = rgb(0xe8e8e8);

/// Where the two pickups' dots sit on the semicircle centred at `c` with radius `r`: together
/// at the bottom for a spread of 0, moving up and out toward left and right as it grows.
pub fn dot_positions(c: Pos2, r: f32, spread: f32) -> (Pos2, Pos2) {
    let sp = spread.clamp(0.0, 1.0);
    let a = sp * std::f32::consts::FRAC_PI_2;
    let rho = r * (0.2 + 0.8 * sp);
    let d = vec2(a.sin() * rho, -a.cos() * rho);
    (c + vec2(-d.x, d.y), c + d)
}

/// The Key Spread lines' angles from straight up (radians): the low-note line and the
/// high-note line, together at 0 and apart to the sides at ±1.
pub fn key_line_angles(key: f32) -> (f32, f32) {
    let a = key.clamp(-1.0, 1.0) * std::f32::consts::FRAC_PI_2;
    (-a, a)
}

/// The spread after a drag of `dy` screen pixels (up is negative) on the semicircle.
pub fn pickup_after_drag(spread: f32, dy: f32, r: f32) -> f32 {
    (spread - dy / (r * 1.2)).clamp(0.0, 1.0)
}

/// The Key Spread after a horizontal drag of `dx` pixels on the ring.
pub fn key_after_drag(key: f32, dx: f32, r: f32) -> f32 {
    (key + dx / (r * 2.0)).clamp(-1.0, 1.0)
}

fn caption(p: &Pane, x: f32, y: f32, text: &str) {
    p.text(x, y, Align2::CENTER_CENTER, text, 10.0, p.skin.dim);
}

/// The Spread Pickup semicircle and the Key Spread ring, with their captions.
pub fn spread_controls(p: &mut Pane, sx: f32, sy: f32) {
    // semicircle (centre at its bottom middle)
    let r = 40.0;
    let c = p.rect(sx + r, sy + r, 0.0, 0.0).min;
    let hit = Rect::from_min_max(c - vec2(r, r), c + vec2(r, 6.0));
    let sp = p.get(s::SPREAD_PICK);
    let resp = p.ui.interact(hit, egui::Id::unique(("sc-spread-pick", p.t)), Sense::click_and_drag()).on_hover_text(format!("Spread Pickup: {}", p.shown(s::SPREAD_PICK, sp)));
    let pt = p.painter();
    let arc: Vec<Pos2> = (0..=24).map(|k| {
        let a = std::f32::consts::PI * (k as f32 / 24.0);
        c + vec2(-a.cos() * r, -a.sin() * r)
    }).collect();
    pt.add(egui::Shape::line(arc.clone(), Stroke::new(1.5, Color32::from_gray(0x70))));
    pt.line_segment([c - vec2(r, 0.0), c + vec2(r, 0.0)], Stroke::new(1.0, Color32::from_gray(0x48)));
    let (a, b) = dot_positions(c, r - 4.0, sp);
    for d in [a, b] {
        pt.circle_filled(d, 4.0, DOT);
        pt.circle_stroke(d, 4.0, Stroke::new(1.0, Color32::BLACK));
    }
    if resp.double_clicked() {
        p.put(s::SPREAD_PICK, 0.0);
    } else if resp.dragged() {
        p.put(s::SPREAD_PICK, pickup_after_drag(sp, resp.drag_delta().y, r));
    }
    caption(p, sx + r, sy + r + 12.0, "Spread Pickup");

    // ring
    let rr = 24.0;
    let kc = p.rect(sx + 2.0 * r + 36.0, sy + 28.0, 0.0, 0.0).min;
    let khit = Rect::from_center_size(kc, vec2(rr * 2.0 + 6.0, rr * 2.0 + 6.0));
    let key = p.get(s::SPREAD_KEY);
    let kresp = p.ui.interact(khit, egui::Id::unique(("sc-spread-key", p.t)), Sense::click_and_drag()).on_hover_text(format!("Spread Key: {}", p.shown(s::SPREAD_KEY, key)));
    let pt = p.painter();
    pt.circle_stroke(kc, rr, Stroke::new(1.5, Color32::from_gray(0x70)));
    let (l0, l1) = key_line_angles(key);
    for ang in [l0, l1] {
        let dir = vec2(ang.sin(), -ang.cos());
        pt.line_segment([kc + dir * (rr * 0.55), kc + dir * rr], Stroke::new(2.0, LINE));
    }
    let (da, db) = dot_positions(kc, rr * 0.8, p.get(s::SPREAD_PICK));
    for d in [da, db] {
        pt.circle_filled(d, 2.5, DOT);
    }
    if kresp.double_clicked() {
        p.put(s::SPREAD_KEY, 0.0);
    } else if kresp.dragged() {
        p.put(s::SPREAD_KEY, key_after_drag(key, kresp.drag_delta().x, rr));
    }
    caption(p, sx + 2.0 * r + 36.0, sy + r + 12.0, "Spread Key");
}

/// A horizontal slider whose handle is an arrowhead pointing at the track.
pub fn arrow_slider(p: &mut Pane, x: f32, y: f32, w: f32, id: u32, label: &str, col: Color32) {
    p.text(x, y - 1.0, Align2::LEFT_CENTER, label, 10.0, col);
    let r = p.rect(x, y + 5.0, w, 16.0);
    let pr = p.prm(id);
    let v = p.get(id);
    let resp = p.ui.interact(r, egui::Id::unique(("sc-arrow", p.t, id)), Sense::click_and_drag()).on_hover_text(format!("{}: {}", pr.name, p.shown(id, v)));
    let track = Rect::from_center_size(pos2(r.center().x, r.max.y - 4.0), vec2(r.width() - 10.0, 3.0));
    let f = ((v - pr.min) / (pr.max - pr.min).max(1e-9)).clamp(0.0, 1.0);
    let hx = track.min.x + track.width() * f;
    let pt = p.painter();
    pt.rect_filled(track, 1.5, Color32::from_gray(0x16));
    pt.rect_filled(Rect::from_min_max(track.min, pos2(hx, track.max.y)), 1.5, col.gamma_multiply(0.8));
    // (a morphable parameter: a red dot at its value at the current morph position)
    if let Some(mv) = crate::sculptwin::morph_dot_value(p, id) {
        let mx = track.min.x + track.width() * ((mv - pr.min) / (pr.max - pr.min).max(1e-9)).clamp(0.0, 1.0);
        p.painter().circle_filled(pos2(mx, track.center().y), 2.5, Color32::from_rgb(0xe0, 0x30, 0x30));
    }
    pt.add(egui::Shape::convex_polygon(vec![pos2(hx - 5.0, r.min.y + 1.0), pos2(hx + 5.0, r.min.y + 1.0), pos2(hx, track.min.y - 1.0)], Color32::from_gray(0xdc), Stroke::new(1.0, Color32::BLACK)));
    if resp.double_clicked() {
        p.put(id, pr.default);
    } else if resp.dragged() || resp.clicked() {
        if let Some(pp) = resp.interact_pointer_pos() {
            p.put(id, pr.min + ((pp.x - track.min.x) / track.width()).clamp(0.0, 1.0) * (pr.max - pr.min));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dots_start_together_and_move_up_and_out_toward_left_and_right() {
        let c = pos2(100.0, 100.0);
        let (a0, b0) = dot_positions(c, 40.0, 0.0);
        assert!((a0.x - b0.x).abs() < 1e-3, "together at spread 0");
        let (a1, b1) = dot_positions(c, 40.0, 1.0);
        assert!(a1.x < c.x - 39.0 && b1.x > c.x + 39.0, "out to L and R");
        let (am, _) = dot_positions(c, 40.0, 0.5);
        assert!(am.y < a0.y, "they rise as the spread grows");
    }

    #[test]
    fn dragging_the_semicircle_upward_widens_and_downward_narrows() {
        assert!(pickup_after_drag(0.2, -20.0, 40.0) > 0.2);
        assert!(pickup_after_drag(0.2, 20.0, 40.0) < 0.2);
        assert_eq!(pickup_after_drag(0.9, -500.0, 40.0), 1.0);
    }

    #[test]
    fn key_lines_open_symmetrically_and_swap_for_negative_values() {
        assert_eq!(key_line_angles(0.0), (0.0, 0.0));
        let (l, h) = key_line_angles(1.0);
        assert!(l < 0.0 && h > 0.0);
        let (l2, h2) = key_line_angles(-1.0);
        assert!(l2 > 0.0 && h2 < 0.0);
        assert!(key_after_drag(0.0, 48.0, 24.0) > 0.9);
    }
}

pub const COMMANDS: &[&str] = &[];
