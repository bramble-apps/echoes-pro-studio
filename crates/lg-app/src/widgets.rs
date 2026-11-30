//! Studio's controls, drawn as Logic's: the knob (Smart Controls, plug-in windows, the pan knob),
//! the value slot (Region inspector rows: drag up or down, double-click to type, a menu for
//! choices) and the disclosure header. Logic's gestures (interactions/DRAGS.txt): drag up or
//! down to change, Shift for fine steps, Option-click for the default, double-click to type.

#[allow(unused_imports)]
use crate::menuscroll::{PopupFit as _, ResponseFit as _, UiFit as _};
use egui::{pos2, vec2, Align2, Color32, Rect, Sense, Stroke};

use crate::look;

/// A knob with its label under it and the value above while it's dragged. Returns true when the
/// value changed.
pub fn knob(ui: &mut egui::Ui, r: Rect, id: egui::Id, value: &mut f32, min: f32, max: f32, default: f32, label: &str, shown: &dyn Fn(f32) -> String) -> bool {
    knob_ex(ui, r, id, value, min, max, default, label, shown, 6.0)
}

/// The knob, its label allowed `pad` points past the knob's sides (a long label under a small
/// knob).
#[allow(clippy::too_many_arguments)]
pub fn knob_ex(ui: &mut egui::Ui, r: Rect, id: egui::Id, value: &mut f32, min: f32, max: f32, default: f32, label: &str, shown: &dyn Fn(f32) -> String, pad: f32) -> bool {
    let p = ui.painter().clone();
    let d = r.width().min(r.height() - 18.0) - 4.0;
    let c = pos2(r.center().x, r.min.y + d / 2.0 + 2.0);
    let kr = Rect::from_center_size(c, vec2(d, d));
    let resp = ui.interact(kr, id, Sense::click_and_drag()).on_hover_text(crate::helptags::param_tag(label, &shown(*value), &shown(default)));
    let mut changed = false;
    // (the last clicked parameter: = / - and ⇧= / ⇧- step it, settings8.rs)
    if resp.clicked() || resp.drag_started() {
        crate::settings8::clicked_param(id);
    }
    if let Some(n) = crate::settings8::param_steps(id) {
        let unit = if max - min >= 20.0 { 1.0 } else { (max - min) / 100.0 };
        let v = (*value + n * unit).clamp(min, max);
        if v != *value {
            *value = v;
            changed = true;
        }
    }
    if resp.dragged() {
        let fine = ui.input(|i| i.modifiers.shift);
        let span = max - min;
        let step = -resp.drag_delta().y / if fine { 600.0 } else { 150.0 } * span;
        let v = (*value + step).clamp(min, max);
        if v != *value {
            *value = v;
            changed = true;
        }
    }
    // (a two-finger trackpad swipe: finer, finescroll.rs)
    changed |= crate::finescroll::apply(ui, &resp, value, min, max);
    if resp.double_clicked() || (resp.clicked() && ui.input(|i| i.modifiers.alt)) {
        *value = default;
        changed = true;
    } else if let (true, Some(pp)) = (crate::gesture::command_click(ui, &resp), resp.interact_pointer_pos()) {
        // Command-click on the ring: the value at that point (gesture.rs)
        *value = crate::gesture::ring_value(c, pp, min, max);
        changed = true;
    }
    let frac = if max > min { (*value - min) / (max - min) } else { 0.0 };
    // the ring: 300° of travel, lit from the start (or from the centre for bipolar values)
    let start = std::f32::consts::PI * (0.5 + 1.0 / 6.0);
    let sweep = std::f32::consts::PI * 5.0 / 3.0;
    let ring = |a0: f32, a1: f32, col: Color32, w: f32| {
        let n = 32;
        let pts: Vec<egui::Pos2> = (0..=n).map(|k| {
            let a = a0 + (a1 - a0) * k as f32 / n as f32;
            c + vec2(a.cos(), a.sin()) * (d / 2.0 - 1.5)
        }).collect();
        p.add(egui::Shape::line(pts, Stroke::new(w, col)));
    };
    ring(start, start + sweep, look::lcd_bg(), 3.0);
    let bipolar = min < 0.0 && max > 0.0;
    let zero = if bipolar { -min / (max - min) } else { 0.0 };
    let (a0, a1) = (start + sweep * zero.min(frac), start + sweep * zero.max(frac));
    if a1 > a0 + 0.001 {
        ring(a0, a1, look::accent(), 3.0);
    }
    p.circle_filled(c, d / 2.0 - 5.0, Color32::from_gray(if resp.hovered() || resp.dragged() { 0x5a } else { 0x4a }));
    let a = start + sweep * frac;
    p.line_segment([c + vec2(a.cos(), a.sin()) * (d / 2.0 - 12.0).max(2.0), c + vec2(a.cos(), a.sin()) * (d / 2.0 - 6.0)], Stroke::new(2.0, Color32::WHITE));
    let text = if resp.dragged() || resp.hovered() { shown(*value) } else { label.to_string() };
    // (a long name gets a smaller size, then an ellipsis: never cut off at both sides)
    let (text, size) = fit_label(&p, &text, r.width() + 2.0 * pad, 11.0);
    p.with_clip_rect(r.expand2(vec2(pad, 0.0))).text(pos2(r.center().x, r.max.y - 8.0), Align2::CENTER_CENTER, text, look::regular(size), if resp.dragged() { look::text() } else { look::text_dim() });
    if resp.dragged() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeVertical);
    }
    changed
}

/// An inspector row's value: drag up or down (Option: fine, Shift: by ten steps), double-click to type, Option-click
/// for the default. Returns true when changed.
pub fn value_slot(ui: &mut egui::Ui, r: Rect, id: egui::Id, value: &mut f32, min: f32, max: f32, default: f32, step: f32, shown: &dyn Fn(f32) -> String) -> bool {
    let typing_id = id.with("typing");
    let mut typing: Option<String> = ui.data(|d| d.get_temp(typing_id));
    let mut changed = false;
    if let Some(t) = typing.as_mut() {
        let te = ui.put(r, egui::TextEdit::singleline(t).font(look::regular(12.0)).align(egui::Align2::RIGHT_CENTER));
        crate::widgets::focus_once(ui, &te);
        if te.lost_focus() {
            if let Ok(v) = t.trim().trim_end_matches('%').trim().parse::<f32>() {
                *value = v.clamp(min, max);
                changed = true;
            }
            ui.data_mut(|d| d.remove::<String>(typing_id));
        } else {
            ui.data_mut(|d| d.insert_temp(typing_id, t.clone()));
        }
        return changed;
    }
    let resp = ui.interact(r, id, Sense::click_and_drag());
    if resp.hovered() || resp.dragged() {
        ui.painter().rect_filled(r, 3.0, look::group_bg());
        ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeVertical);
    }
    // (the last clicked parameter: = / - and ⇧= / ⇧- step it, settings8.rs)
    if resp.clicked() || resp.drag_started() {
        crate::settings8::clicked_param(id);
    }
    if let Some(n) = crate::settings8::param_steps(id) {
        let v = (*value + n * step).clamp(min, max);
        if v != *value {
            *value = v;
            changed = true;
        }
    }
    ui.painter().text(pos2(r.max.x - 4.0, r.center().y), Align2::RIGHT_CENTER, shown(*value), look::regular(12.0), look::text());
    if resp.dragged() {
        // (Option: smaller steps; Shift: larger ones, ten steps at a time, as Logic's numeric
        // fields)
        let fine = ui.input(|i| i.modifiers.alt);
        let step = if ui.input(|i| i.modifiers.shift && !i.modifiers.alt) { step * 10.0 } else { step };
        let acc_id = id.with("acc");
        let mut acc: f32 = ui.data(|d| d.get_temp(acc_id)).unwrap_or(0.0);
        acc += -resp.drag_delta().y / if fine { 12.0 } else { 4.0 };
        let steps = acc.trunc();
        acc -= steps;
        ui.data_mut(|d| d.insert_temp(acc_id, acc));
        if steps != 0.0 {
            *value = (*value + steps * step).clamp(min, max);
            changed = true;
        }
    }
    // (a two-finger trackpad swipe: step by step, finer than a drag, finescroll.rs)
    changed |= crate::finescroll::apply_steps(ui, &resp, value, min, max, step);
    if resp.clicked() && ui.input(|i| i.modifiers.alt) {
        *value = default;
        changed = true;
    }
    if resp.double_clicked() {
        ui.data_mut(|d| d.insert_temp(typing_id, shown(*value)));
    }
    changed
}

/// A choice row's value with a menu (Logic's pop-up slots: Quantize, Loop…).
pub fn choice_slot(ui: &mut egui::Ui, r: Rect, id: egui::Id, current: usize, choices: &[&str]) -> Option<usize> {
    let resp = ui.interact(r, id, Sense::click());
    if resp.hovered() {
        ui.painter().rect_filled(r, 3.0, look::group_bg());
    }
    let text = choices.get(current).copied().unwrap_or("");
    ui.painter().text(pos2(r.max.x - 16.0, r.center().y), Align2::RIGHT_CENTER, text, look::regular(12.0), look::text());
    let m = pos2(r.max.x - 7.0, r.center().y);
    for dy in [-2.5f32, 2.5] {
        let s = dy.signum();
        ui.painter().line_segment([m + vec2(-3.0, dy - s * 1.5), m + vec2(0.0, dy + s * 1.5)], Stroke::new(1.2, look::text_dim()));
        ui.painter().line_segment([m + vec2(0.0, dy + s * 1.5), m + vec2(3.0, dy - s * 1.5)], Stroke::new(1.2, look::text_dim()));
    }
    let mut out = None;
    egui::Popup::menu(&resp).show_fit(|ui| {
        for (i, c) in choices.iter().enumerate() {
            if *c == "---" {
                ui.separator();
                continue;
            }
            // "## Group": a heading over the entries after it
            if let Some(h) = c.strip_prefix("## ") {
                ui.label(egui::RichText::new(h).font(look::semibold(11.0)).color(look::text_dim()));
                continue;
            }
            if ui.add(egui::Button::selectable(i == current, *c)).clicked() {
                out = Some(i);
                ui.close();
            }
        }
    });
    out
}

/// A checkbox row's value (Logic's small square box at the right).
pub fn check_slot(ui: &mut egui::Ui, r: Rect, id: egui::Id, on: &mut bool) -> bool {
    let b = Rect::from_center_size(pos2(r.max.x - 10.0, r.center().y), vec2(14.0, 14.0));
    let resp = ui.interact(r, id, Sense::click());
    let p = ui.painter();
    p.rect_filled(b, 3.0, if *on { look::accent() } else { look::lcd_bg() });
    p.rect_stroke(b, 3.0, Stroke::new(1.0, look::line()), egui::StrokeKind::Inside);
    if *on {
        p.line_segment([b.center() + vec2(-3.5, 0.0), b.center() + vec2(-1.0, 3.0)], Stroke::new(1.8, Color32::WHITE));
        p.line_segment([b.center() + vec2(-1.0, 3.0), b.center() + vec2(4.0, -3.5)], Stroke::new(1.8, Color32::WHITE));
    }
    if resp.clicked() {
        *on = !*on;
        return true;
    }
    false
}

/// A disclosure header: the label, a chevron at the right (› closed, ⌄ open). Returns true when
/// clicked.
pub fn disclosure(ui: &mut egui::Ui, r: Rect, id: egui::Id, label: &str, value: &str, open: bool) -> bool {
    let p = ui.painter();
    let resp = ui.interact(r, id, Sense::click());
    p.text(pos2(r.min.x + 12.0, r.center().y), Align2::LEFT_CENTER, label, look::bold(13.0), look::text());
    let lw = p.layout_no_wrap(label.to_string(), look::bold(13.0), look::text()).size().x;
    // (a long name ends in "…" before the arrow, as Logic's "Region: Keyboard Player -…")
    let room = r.max.x - 30.0 - (r.min.x + 16.0 + lw);
    let mut job = egui::text::LayoutJob::simple_singleline(value.to_string(), look::regular(13.0), look::text_dim());
    job.wrap = egui::text::TextWrapping { max_width: room.max(0.0), max_rows: 1, break_anywhere: true, overflow_character: Some('…') };
    let galley = p.layout_job(job);
    p.galley(pos2(r.min.x + 16.0 + lw, r.center().y - galley.size().y / 2.0), galley, look::text_dim());
    let m = pos2(r.max.x - 18.0, r.center().y);
    let col = if resp.hovered() { look::text() } else { look::text_dim() };
    crate::glyphs::paint(&p, Rect::from_center_size(m, vec2(14.0, 14.0)), if open { crate::glyphs::ph::CARET_DOWN } else { crate::glyphs::ph::CARET_RIGHT }, 13.0, col);
    p.hline(r.x_range(), r.max.y, Stroke::new(1.0, look::line()));
    resp.clicked()
}

/// A typing field that has just opened takes the keyboard once; after that it keeps it only
/// while it has it, so a click elsewhere ends the typing (and Escape too), as Logic's fields do.
/// (Asking for focus every frame would take it straight back and the field would never close.)
pub fn focus_once(ui: &egui::Ui, te: &egui::Response) {
    let key = te.id.with("focused-once");
    let done: bool = ui.data(|d| d.get_temp(key)).unwrap_or(false);
    if !done {
        te.request_focus();
        ui.data_mut(|d| d.insert_temp(key, true));
    }
    if te.lost_focus() {
        ui.data_mut(|d| d.remove::<bool>(key));
    }
}

/// `text` at `size`, or down to 2 points smaller, or ended with "…", to fit in `max_w` points.
pub fn fit_label(p: &egui::Painter, text: &str, max_w: f32, size: f32) -> (String, f32) {
    let w = |t: &str, s: f32| p.layout_no_wrap(t.to_string(), look::regular(s), egui::Color32::WHITE).size().x;
    for s in [size, size - 1.0, size - 2.0] {
        if w(text, s) <= max_w {
            return (text.to_string(), s);
        }
    }
    let s = size - 2.0;
    let mut chars: Vec<char> = text.chars().collect();
    while !chars.is_empty() {
        chars.pop();
        let t = format!("{}…", chars.iter().collect::<String>().trim_end());
        if w(&t, s) <= max_w {
            return (t, s);
        }
    }
    (String::new(), s)
}
