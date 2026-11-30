//! Delay Designer in a surround instance: the surround panner that replaces the Pan field in the
//! Tap parameter bar. The blue dot is the selected tap's echo: its direction is the surround
//! angle, its distance from the centre the diversity (0 at the rim, 1 at the centre). Dragging
//! moves both; Command-drag changes only the diversity, Option-Command-drag only the angle,
//! Option-click on the dot resets both. (Pan view in the Tap display adjusts only the angle.)

use egui::{Color32, Rect, Sense, Stroke, pos2, vec2};

use crate::look;

const BLUE: Color32 = Color32::from_rgb(0x46, 0x9e, 0xf5);

/// The angle and diversity (0..1) after the puck is dragged to (x right, y front), each within the
/// unit circle. `diversity_only` keeps the angle (Command), `angle_only` keeps the diversity
/// (Option-Command).
pub fn drag(angle: f32, diversity: f32, x: f32, y: f32, diversity_only: bool, angle_only: bool) -> (f32, f32) {
    let r = (x * x + y * y).sqrt().min(1.0);
    let a = if !diversity_only && r > 1e-4 { x.atan2(y).to_degrees() } else { angle };
    let d = if angle_only { diversity } else { 1.0 - r };
    (a, d.clamp(0.0, 1.0))
}

/// The dot's place in the unit circle for an angle and a diversity.
pub fn puck(angle: f32, diversity: f32) -> (f32, f32) {
    let r = 1.0 - diversity.clamp(0.0, 1.0);
    let a = angle.to_radians();
    (a.sin() * r, a.cos() * r)
}

/// Draws the panner in `r` (square); the new (angle, diversity) when the user changed them.
pub fn panner(ui: &mut egui::Ui, r: Rect, id: egui::Id, angle: f32, diversity: f32) -> Option<(f32, f32)> {
    let p = ui.painter().clone();
    let c = r.center();
    let rad = r.width().min(r.height()) / 2.0 - 3.0;
    p.circle_filled(c, rad, look::lcd_bg());
    p.circle_stroke(c, rad, Stroke::new(1.0, look::line()));
    p.circle_stroke(c, rad * 0.5, Stroke::new(0.5, look::line()));
    p.line_segment([pos2(c.x, c.y - rad), pos2(c.x, c.y + rad)], Stroke::new(0.5, look::line()));
    p.line_segment([pos2(c.x - rad, c.y), pos2(c.x + rad, c.y)], Stroke::new(0.5, look::line()));
    let (px, py) = puck(angle, diversity);
    let dot = pos2(c.x + px * rad, c.y - py * rad);
    p.line_segment([c, dot], Stroke::new(1.0, BLUE.gamma_multiply(0.5)));
    p.circle_filled(dot, 5.0, BLUE);
    let resp = ui.interact(r, id, Sense::click_and_drag()).on_hover_text(format!("Surround angle {angle:.0}°, diversity {:.0} %", diversity * 100.0));
    let m = ui.input(|i| i.modifiers);
    if resp.clicked() && m.alt && !m.command {
        return Some((0.0, 0.0));
    }
    if resp.dragged()
        && let Some(pt) = resp.interact_pointer_pos()
    {
        let (x, y) = ((pt.x - c.x) / rad, -(pt.y - c.y) / rad);
        // (Option-Command: Ctrl+Alt here)
        let angle_only = m.command && m.alt;
        let diversity_only = m.command && !m.alt;
        return Some(drag(angle, diversity, x, y, diversity_only, angle_only));
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drag_sets_angle_and_diversity() {
        // straight right, halfway out: angle 90, diversity 0.5
        let (a, d) = drag(0.0, 0.0, 0.5, 0.0, false, false);
        assert!((a - 90.0).abs() < 0.01 && (d - 0.5).abs() < 0.01);
        // Command: only the diversity moves
        let (a, d) = drag(30.0, 0.0, 0.0, -1.0, true, false);
        assert!((a - 30.0).abs() < 0.01 && d.abs() < 0.01);
        let (a, d) = drag(30.0, 0.2, 0.0, 0.25, true, false);
        assert!((a - 30.0).abs() < 0.01 && (d - 0.75).abs() < 0.01);
        // Option-Command: only the angle moves
        let (a, d) = drag(30.0, 0.2, -1.0, 0.0, false, true);
        assert!((a + 90.0).abs() < 0.01 && (d - 0.2).abs() < 0.01);
    }

    #[test]
    fn puck_round_trip() {
        let (x, y) = puck(90.0, 0.5);
        let (a, d) = drag(0.0, 0.0, x, y, false, false);
        assert!((a - 90.0).abs() < 0.01 && (d - 0.5).abs() < 0.01);
    }
}
