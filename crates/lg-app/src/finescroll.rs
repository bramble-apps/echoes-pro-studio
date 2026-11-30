//! Logic (Various windows): "Two-finger swipe on a trackpad: move onscreen control with finer
//! resolution". On Linux a trackpad swipe arrives as a scroll with pixel-precise deltas (winit
//! MouseScrollDelta::PixelDelta → egui Event::MouseWheel, unit Point), a mouse wheel as line
//! steps (unit Line). egui's smooth_scroll_delta mixes both, so this reads the raw events: over a
//! knob, fader, slider or numeric field, a Point-unit scroll moves the value continuously, in
//! proportion to the swipe and much finer than a drag or a wheel notch; Line-unit wheel notches
//! are left to the control (its step, as before). The swipe is taken from the scroll areas and
//! scrolling views around the control, so the window doesn't scroll as well.
//!
//! One helper for every control: `apply` (a continuous value), `apply_steps` (a stepped numeric
//! field) or `points` (a control with its own value maths).

use egui::{Event, MouseWheelUnit, Vec2};

pub const COMMANDS: &[&str] = &[];

/// Points of swipe for a control's full range (a knob's drag takes 150, Shift-drag 600).
pub const FULL_RANGE_POINTS: f32 = 1200.0;
/// Points of swipe per step of a stepped field (a drag takes 4, Option-drag 12).
pub const STEP_POINTS: f32 = 24.0;

/// This frame's trackpad scroll in points (the Point-unit wheel events), egui's signs: y > 0
/// scrolls up, x > 0 right.
pub fn trackpad_delta(i: &egui::InputState) -> Vec2 {
    i.events
        .iter()
        .filter_map(|e| match e {
            Event::MouseWheel { unit: MouseWheelUnit::Point, delta, modifiers, .. } if !modifiers.command && !modifiers.ctrl => Some(*delta),
            _ => None,
        })
        .fold(Vec2::ZERO, |a, d| a + d)
}

/// The swipe as one signed amount: the larger axis, up and right increasing.
pub fn amount(d: Vec2) -> f32 {
    if d.y.abs() >= d.x.abs() { d.y } else { d.x }
}

/// The value after `points` of swipe on a control spanning min..max: proportional, clamped.
pub fn fine_value(value: f32, min: f32, max: f32, points: f32) -> f32 {
    (value + points / FULL_RANGE_POINTS * (max - min)).clamp(min.min(max), max.max(min))
}

/// Whole steps from `points` of swipe with the carried remainder `acc`: (steps, new remainder).
pub fn fine_steps(acc: f32, points: f32) -> (f32, f32) {
    let a = acc + points / STEP_POINTS;
    let n = a.trunc();
    (n, a - n)
}

fn claim_id() -> egui::Id {
    egui::Id::unique("finescroll-claim")
}

/// The trackpad swipe for a hovered control (not while it is dragged), in points; it is taken
/// from the scroll areas around it. 0 when there is none.
pub fn points(ui: &egui::Ui, resp: &egui::Response) -> f32 {
    if resp.dragged() || !resp.contains_pointer() {
        return 0.0;
    }
    let d = ui.input(trackpad_delta);
    let now = ui.input(|i| i.time);
    let recent = ui.ctx().data(|m| m.get_temp::<(f64, egui::Rect)>(claim_id())).is_some_and(|(t, r)| now - t < 0.3 && r == resp.rect);
    if d == Vec2::ZERO && !recent {
        return 0.0;
    }
    // (egui smooths a fast swipe over a few frames: keep taking it while the swipe lasts)
    ui.ctx().input_mut(|i| i.smooth_scroll_delta = Vec2::ZERO);
    if d != Vec2::ZERO {
        ui.ctx().data_mut(|m| m.insert_temp(claim_id(), (now, resp.rect)));
    }
    amount(d)
}

/// A control under the pointer took a trackpad swipe just now: views that scroll themselves
/// from smooth_scroll_delta before their controls draw (the Mixer's strips) leave it alone.
pub fn claimed(ctx: &egui::Context) -> bool {
    let (now, at) = ctx.input(|i| (i.time, i.pointer.hover_pos()));
    ctx.data(|m| m.get_temp::<(f64, egui::Rect)>(claim_id())).is_some_and(|(t, r)| now - t < 0.3 && at.is_some_and(|p| r.contains(p)))
}

/// Moves a continuous control's value by a trackpad swipe over it; true when it changed.
pub fn apply(ui: &egui::Ui, resp: &egui::Response, value: &mut f32, min: f32, max: f32) -> bool {
    let pts = points(ui, resp);
    if pts == 0.0 {
        return false;
    }
    let v = fine_value(*value, min, max, pts);
    let ch = v != *value;
    *value = v;
    ch
}

/// Moves a stepped field by whole steps of a trackpad swipe (the remainder carried in the
/// control's memory); true when it changed.
pub fn apply_steps(ui: &egui::Ui, resp: &egui::Response, value: &mut f32, min: f32, max: f32, step: f32) -> bool {
    let pts = points(ui, resp);
    if pts == 0.0 {
        return false;
    }
    let acc_id = resp.id.with("finescroll-acc");
    let acc: f32 = ui.data(|d| d.get_temp(acc_id)).unwrap_or(0.0);
    let (n, rest) = fine_steps(acc, pts);
    ui.data_mut(|d| d.insert_temp(acc_id, rest));
    if n == 0.0 {
        return false;
    }
    let v = (*value + n * step).clamp(min, max);
    let ch = v != *value;
    *value = v;
    ch
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wheel(unit: MouseWheelUnit, delta: Vec2) -> Event {
        Event::MouseWheel { unit, delta, phase: egui::TouchPhase::Move, source: egui::MouseWheelSource::Unknown, modifiers: egui::Modifiers::NONE }
    }

    #[test]
    fn only_trackpad_points_count() {
        let mut i = egui::InputState::default();
        i.events = vec![wheel(MouseWheelUnit::Point, egui::vec2(0.0, 3.0)), wheel(MouseWheelUnit::Line, egui::vec2(0.0, 1.0)), wheel(MouseWheelUnit::Point, egui::vec2(1.0, 2.5))];
        assert_eq!(trackpad_delta(&i), egui::vec2(1.0, 5.5));
        i.events = vec![wheel(MouseWheelUnit::Line, egui::vec2(0.0, -1.0))];
        assert_eq!(trackpad_delta(&i), Vec2::ZERO);
        assert_eq!(amount(egui::vec2(-4.0, 1.0)), -4.0);
        assert_eq!(amount(egui::vec2(1.0, -2.0)), -2.0);
    }

    #[test]
    fn fine_value_is_proportional_and_finer_than_a_drag() {
        // a 12-point swipe on a 0..100 knob: 1 unit (a 12-point drag moves it 8)
        assert!((fine_value(50.0, 0.0, 100.0, 12.0) - 51.0).abs() < 1e-4);
        assert!((fine_value(50.0, 0.0, 100.0, -6.0) - 49.5).abs() < 1e-4);
        assert_eq!(fine_value(99.9, 0.0, 100.0, 120.0), 100.0);
        assert_eq!(fine_value(-0.5, -1.0, 1.0, -1e6), -1.0);
        // twice the swipe, twice the change
        let a = fine_value(0.0, 0.0, 1.0, 10.0);
        let b = fine_value(0.0, 0.0, 1.0, 20.0);
        assert!((b - 2.0 * a).abs() < 1e-6);
        // a knob drag of the same points moves 8× as far; a wheel notch (egui: 40 points per
        // line) is left to the control
        let drag = 12.0 / 150.0 * 100.0;
        assert!(drag / (fine_value(0.0, 0.0, 100.0, 12.0)) >= 8.0 - 1e-3);
    }

    #[test]
    fn fine_steps_carry_the_remainder() {
        let (n, r) = fine_steps(0.0, 10.0);
        assert_eq!(n, 0.0);
        let (n, r) = fine_steps(r, 20.0);
        assert_eq!(n, 1.0);
        assert!((r - 6.0 / 24.0).abs() < 1e-5);
        let (n, _) = fine_steps(0.0, -50.0);
        assert_eq!(n, -2.0);
    }
}
