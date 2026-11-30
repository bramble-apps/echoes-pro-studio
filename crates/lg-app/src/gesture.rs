//! Logic's plug-in window gestures for sliders and rotary knobs, shared by the plug-in windows
//! (the Controls view's rows, widgets::knob, synthui::silver_knob):
//! - a slider moves by dragging (from where it is, not to the click); Command-clicking
//!   (Ctrl on Linux) in its range sets the clicked value;
//! - a rotary knob turns by dragging vertically; Command-clicking its ring sets the value at
//!   the clicked point of the ring;
//! - Option-click or double-click resets (each control keeps that itself).

use egui::Pos2;

/// The knobs' ring: from `RING_START` (radians, lower left) over `RING_SWEEP` clockwise.
pub const RING_START: f32 = std::f32::consts::PI * (0.5 + 1.0 / 6.0);
pub const RING_SWEEP: f32 = std::f32::consts::PI * 5.0 / 3.0;

/// The click is a Command-click (Ctrl on Linux).
pub fn command_click(ui: &egui::Ui, resp: &egui::Response) -> bool {
    resp.clicked() && ui.input(|i| i.modifiers.command)
}

/// The fraction (0…1) of a slider of `len` points after a drag of `delta` points from `f`.
pub fn slider_drag(f: f32, delta: f32, len: f32) -> f32 {
    (f + delta / len.max(1.0)).clamp(0.0, 1.0)
}

/// The fraction a click at `x` sets on a horizontal slider from `x0` over `len` points.
pub fn slider_at(x: f32, x0: f32, len: f32) -> f32 {
    ((x - x0) / len.max(1.0)).clamp(0.0, 1.0)
}

/// The fraction of a knob's ring at point `p` (centre `c`): the angle measured from the ring's
/// start, clockwise; the gap at the bottom goes to the nearer end.
pub fn ring_at(c: Pos2, p: Pos2) -> f32 {
    ring_at_with(c, p, RING_START, RING_SWEEP)
}

/// `ring_at` for a knob whose ring starts at `start` (radians) and sweeps `sweep` clockwise.
pub fn ring_at_with(c: Pos2, p: Pos2, start: f32, sweep: f32) -> f32 {
    let tau = std::f32::consts::TAU;
    let a = (p.y - c.y).atan2(p.x - c.x);
    let rel = (a - start).rem_euclid(tau);
    if rel <= sweep {
        rel / sweep
    } else if rel - sweep < (tau - sweep) / 2.0 {
        1.0
    } else {
        0.0
    }
}

/// A knob's value for a Command-click at `p` on its ring.
pub fn ring_value(c: Pos2, p: Pos2, min: f32, max: f32) -> f32 {
    min + ring_at(c, p) * (max - min)
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::pos2;

    #[test]
    fn sliders_move_relatively_and_jump_on_command_click_points() {
        assert!((slider_drag(0.5, 10.0, 100.0) - 0.6).abs() < 1e-6, "a drag moves from where it is");
        assert_eq!(slider_drag(0.95, 50.0, 100.0), 1.0);
        assert!((slider_at(30.0, 10.0, 100.0) - 0.2).abs() < 1e-6);
    }

    #[test]
    fn the_ring_maps_angles_to_values() {
        let c = pos2(0.0, 0.0);
        // top of the ring: the middle of the range
        assert!((ring_at(c, pos2(0.0, -10.0)) - 0.5).abs() < 1e-4);
        // the start (lower left) and the end (lower right)
        let s = pos2(RING_START.cos() * 10.0, RING_START.sin() * 10.0);
        assert!(ring_at(c, s) < 1e-3);
        let e = RING_START + RING_SWEEP - 0.001;
        assert!(ring_at(c, pos2(e.cos() * 10.0, e.sin() * 10.0)) > 0.99);
        // straight down (the gap): to the nearer end
        let below_right = pos2(1.0, 10.0);
        let below_left = pos2(-1.0, 10.0);
        assert_eq!(ring_at(c, below_right), 1.0);
        assert_eq!(ring_at(c, below_left), 0.0);
        assert!((ring_value(c, pos2(0.0, -10.0), -12.0, 12.0)).abs() < 1e-3);
        // a 270 degree ring starting at 135 degrees: straight up is the middle too
        let (s, w) = (std::f32::consts::PI * 0.75, std::f32::consts::PI * 1.5);
        assert!((ring_at_with(c, pos2(0.0, -10.0), s, w) - 0.5).abs() < 1e-4);
        assert!((ring_at_with(c, pos2(10.0, 0.0), s, w) - 5.0 / 6.0).abs() < 1e-4);
    }
}
