//! The Smart Controls knob, drawn as Logic 13's own (non-plug-in) knobs measure: no Smart Controls
//! screenshot is in the research yet, so the shape comes from the channel strip's pan knob
//! (ui-drum-machine-designer-pads.png @2x, scaled to the Smart Controls size): a #080808 ring
//! 4/35 of the knob's width with a gap at the bottom (it runs ±154.5° from the top), a flat
//! #686868 cap filling the ring's inside with a 0.5 pt rim lighter at the top (#9D9D9D) than at
//! the bottom (#707070), a white pointer 1/35 wide and 2.75/35 long starting 2/35 inside the cap's
//! edge, and the value arc as thick as the ring: from the start, or from the centre for values
//! centred on zero (pan, EQ gains: Logic's pan knob shows a hairline at the top when centred).
//!
//! Gestures as Logic's knobs (interactions/DRAGS.txt): drag up or down (Shift: fine), Option-click
//! for the default, double-click to type a value, the help tag with the value while hovered or
//! dragged.

use egui::{pos2, vec2, Align2, Color32, Pos2, Rect, Sense, Stroke};

use crate::look;

/// The measured proportions, as fractions of the knob's outer diameter (35 pt in Logic).
pub const RING: f32 = 4.0 / 35.0;
pub const POINTER_W: f32 = 1.0 / 35.0;
pub const POINTER_LEN: f32 = 2.75 / 35.0;
pub const POINTER_INSET: f32 = 2.0 / 35.0;
/// Half the ring's travel, from the top (degrees).
pub const HALF_SWEEP_DEG: f32 = 154.5;

pub const RING_COL: Color32 = Color32::from_rgb(0x08, 0x08, 0x08);
pub const CAP_COL: Color32 = Color32::from_rgb(0x68, 0x68, 0x68);
pub const RIM_TOP: Color32 = Color32::from_rgb(0x9d, 0x9d, 0x9d);
pub const RIM_BOTTOM: Color32 = Color32::from_rgb(0x70, 0x70, 0x70);
/// The value arc: Logic 13's channel strip green (the Smart Controls' own colour is not measured).
pub const ARC_COL: Color32 = Color32::from_rgb(0x22, 0x8f, 0x3e);

/// The angle (radians, egui's: 0 = right, clockwise) at `frac` of the travel.
pub fn angle(frac: f32) -> f32 {
    let half = HALF_SWEEP_DEG.to_radians();
    -std::f32::consts::FRAC_PI_2 - half + 2.0 * half * frac.clamp(0.0, 1.0)
}

/// The value arc's ends (fractions of the travel) for `frac`, lit from `origin` (0 for a plain
/// value, the centre for a bipolar one). A value at the origin still shows a hairline.
pub fn arc_span(frac: f32, origin: f32) -> (f32, f32) {
    (origin.min(frac), origin.max(frac))
}

/// Whether a parameter `min..max` is centred on zero (pan, EQ gain), so its arc starts there.
pub fn bipolar(min: f32, max: f32) -> bool {
    min < 0.0 && max > 0.0 && (min + max).abs() <= 0.05 * (max - min)
}

/// The rim's colour at angle `a` (egui radians): lighter at the top.
fn rim_at(a: f32) -> Color32 {
    let t = (a.sin() + 1.0) / 2.0; // 0 at the top, 1 at the bottom
    let l = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgb(l(RIM_TOP.r(), RIM_BOTTOM.r()), l(RIM_TOP.g(), RIM_BOTTOM.g()), l(RIM_TOP.b(), RIM_BOTTOM.b()))
}

fn arc(p: &egui::Painter, c: Pos2, rad: f32, a0: f32, a1: f32, w: f32, col: Color32) {
    let n = (((a1 - a0).abs() * rad / 2.0).ceil() as usize).clamp(2, 96);
    let pts: Vec<Pos2> = (0..=n).map(|k| {
        let a = a0 + (a1 - a0) * k as f32 / n as f32;
        c + vec2(a.cos(), a.sin()) * rad
    }).collect();
    p.add(egui::Shape::line(pts, Stroke::new(w, col)));
}

/// Paints the knob (outer diameter `d`, centred at `c`) at `frac`, its arc from `origin`;
/// `dim`: an unmapped slot (ring and cap at half strength, no arc or pointer).
pub fn paint(p: &egui::Painter, c: Pos2, d: f32, frac: f32, origin: Option<f32>, dim: bool) {
    let ring_w = d * RING;
    let mid = d / 2.0 - ring_w / 2.0;
    let fade = |col: Color32| if dim { col.gamma_multiply(0.45) } else { col };
    arc(p, c, mid, angle(0.0), angle(1.0), ring_w, fade(RING_COL));
    let cap_r = d / 2.0 - ring_w;
    p.circle_filled(c, cap_r, fade(CAP_COL));
    // the rim: 0.5 pt, shaded top to bottom
    let n = 24;
    for k in 0..n {
        let (a0, a1) = (std::f32::consts::TAU * k as f32 / n as f32, std::f32::consts::TAU * (k + 1) as f32 / n as f32);
        arc(p, c, cap_r - 0.25, a0, a1, 0.5, fade(rim_at((a0 + a1) / 2.0)));
    }
    if dim {
        return;
    }
    if let Some(o) = origin {
        let (f0, f1) = arc_span(frac, o);
        let (a0, a1) = (angle(f0), angle(f1));
        // (at the origin: Logic's hairline, 0.5 pt across)
        let min_a = 0.5 / mid.max(1.0);
        let (a0, a1) = if a1 - a0 < min_a { ((a0 + a1) / 2.0 - min_a / 2.0, (a0 + a1) / 2.0 + min_a / 2.0) } else { (a0, a1) };
        arc(p, c, mid, a0, a1, ring_w, ARC_COL);
    }
    let a = angle(frac);
    let dir = vec2(a.cos(), a.sin());
    let r0 = cap_r - d * POINTER_INSET;
    p.line_segment([c + dir * r0, c + dir * (r0 - d * POINTER_LEN)], Stroke::new((d * POINTER_W).max(1.0), Color32::WHITE));
}

/// A Smart Controls knob in `r` (the label under it). `origin`: where the arc starts (0, or the
/// centre's value for a bipolar parameter). `parse` turns typed text into a value (double-click).
/// Returns true when the value changed.
#[allow(clippy::too_many_arguments)]
pub fn knob(ui: &mut egui::Ui, r: Rect, id: egui::Id, value: &mut f32, default: f32, origin: f32, label: &str, shown: &dyn Fn(f32) -> String, parse: &dyn Fn(&str) -> Option<f32>) -> bool {
    let p = ui.painter().clone();
    let d = r.width().min(r.height() - 18.0) - 4.0;
    let c = pos2(r.center().x, r.min.y + d / 2.0 + 2.0);
    let kr = Rect::from_center_size(c, vec2(d, d));
    let label_r = Rect::from_center_size(pos2(r.center().x, r.max.y - 8.0), vec2(r.width().max(60.0), 18.0));
    let (changed, resp, typing) = interact(ui, kr, c, id, value, default, label, shown, parse, label_r, look::regular(11.0));
    paint(&p, c, d, *value, Some(origin), false);
    if !typing {
        // (the value while hovered or dragged, as Logic's help tag; the label otherwise)
        let text = if resp.dragged() || resp.hovered() { shown(*value) } else { label.to_string() };
        let (text, size) = crate::widgets::fit_label(&p, &text, r.width() + 12.0, 11.0);
        p.with_clip_rect(r.expand2(vec2(6.0, 0.0))).text(label_r.center(), Align2::CENTER_CENTER, text, look::regular(size), if resp.dragged() { look::text() } else { look::text_dim() });
    }
    changed
}

/// A screen control's handling, whatever it looks like: drag up / down (Shift: fine), the wheel,
/// Option-click = default, Command-click = the value where clicked round `c`, double-click =
/// type a value (in `label_r`, Return sets it), the help tag with the value and the default.
/// Returns (changed, the response, typing).
#[allow(clippy::too_many_arguments)]
pub fn interact(ui: &mut egui::Ui, kr: Rect, c: egui::Pos2, id: egui::Id, value: &mut f32, default: f32, label: &str, shown: &dyn Fn(f32) -> String, parse: &dyn Fn(&str) -> Option<f32>, label_r: Rect, font: egui::FontId) -> (bool, egui::Response, bool) {
    let mut changed = false;
    // typing a value (after a double-click): Return sets it, Escape leaves it
    let typing_id = id.with("typing");
    let typing: Option<String> = ui.data(|dd| dd.get_temp(typing_id));
    let resp = ui.interact(kr, id, Sense::click_and_drag()).on_hover_text(crate::helptags::param_tag(label, &shown(*value), &shown(default)));
    if resp.clicked() || resp.drag_started() {
        crate::settings8::clicked_param(id);
    }
    if let Some(n) = crate::settings8::param_steps(id) {
        let v = (*value + n * 0.01).clamp(0.0, 1.0);
        if v != *value {
            *value = v;
            changed = true;
        }
    }
    if resp.dragged() {
        let fine = ui.input(|i| i.modifiers.shift);
        let v = (*value - resp.drag_delta().y / if fine { 600.0 } else { 150.0 }).clamp(0.0, 1.0);
        if v != *value {
            *value = v;
            changed = true;
        }
        ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeVertical);
    }
    changed |= crate::finescroll::apply(ui, &resp, value, 0.0, 1.0);
    if resp.clicked() && ui.input(|i| i.modifiers.alt) {
        *value = default;
        changed = true;
    } else if resp.double_clicked() {
        ui.data_mut(|dd| dd.insert_temp(typing_id, shown(*value)));
    } else if let (true, Some(pp)) = (crate::gesture::command_click(ui, &resp), resp.interact_pointer_pos()) {
        *value = crate::gesture::ring_value(c, pp, 0.0, 1.0);
        changed = true;
    }
    let is_typing = typing.is_some();
    if let Some(mut t) = typing {
        let te = ui.put(label_r, egui::TextEdit::singleline(&mut t).font(font).align(egui::Align2::CENTER_CENTER));
        crate::widgets::focus_once(ui, &te);
        if te.lost_focus() {
            if !ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                if let Some(v) = parse(&t) {
                    *value = v.clamp(0.0, 1.0);
                    changed = true;
                }
            }
            ui.data_mut(|dd| dd.remove::<String>(typing_id));
        } else {
            ui.data_mut(|dd| dd.insert_temp(typing_id, t));
        }
    }
    (changed, resp, is_typing)
}

/// The leading number in typed text ("-12.5 dB" -> -12.5; "C" / "L" / "R" pan words are not
/// parsed).
pub fn leading_number(s: &str) -> Option<f32> {
    let t = s.trim();
    let end = t.char_indices().find(|&(i, ch)| !(ch.is_ascii_digit() || ch == '.' || ((ch == '-' || ch == '+') && i == 0))).map_or(t.len(), |x| x.0);
    t[..end].parse().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn travel_is_symmetric_with_the_gap_at_the_bottom() {
        let up = -std::f32::consts::FRAC_PI_2;
        assert!((angle(0.5) - up).abs() < 1e-5);
        let half = HALF_SWEEP_DEG.to_radians();
        assert!((angle(0.0) - (up - half)).abs() < 1e-5);
        assert!((angle(1.0) - (up + half)).abs() < 1e-5);
        // the gap: 51° at the bottom, as the measured ring
        assert!((360.0 - 2.0 * HALF_SWEEP_DEG - 51.0).abs() < 0.01);
    }

    #[test]
    fn arcs_start_at_the_origin() {
        assert_eq!(arc_span(0.7, 0.0), (0.0, 0.7));
        assert_eq!(arc_span(0.3, 0.5), (0.3, 0.5));
        assert_eq!(arc_span(0.8, 0.5), (0.5, 0.8));
        assert!(bipolar(-64.0, 63.0));
        assert!(bipolar(-24.0, 24.0));
        assert!(!bipolar(-96.0, 6.0));
        assert!(!bipolar(0.0, 1.0));
    }

    #[test]
    fn measured_proportions() {
        // the 35 pt knob: 4 pt ring, 27 pt cap
        assert!((35.0 - 2.0 * 35.0 * RING - 27.0).abs() < 1e-4);
        assert_eq!(leading_number("-12.5 dB"), Some(-12.5));
        assert_eq!(leading_number(" 40 %"), Some(40.0));
        assert_eq!(leading_number("+3"), Some(3.0));
        assert_eq!(leading_number("C"), None);
    }
}
