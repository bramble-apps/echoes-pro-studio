//! Fuzz-Wah's window: the three effects (Compressor, Fuzz, Wah) as tiles in chain order across
//! the top; dragging a name horizontally changes the order the signal runs through them (the
//! Compressor can go anywhere in the chain). Clicking a tile switches that effect on or off.
//! The parameters follow as rows.

use egui::{Align2, Rect, Sense, Stroke, pos2, vec2};
use lg_dsp::Param;
use lg_fx::more_fx::{FW_ORDER, FW_ORDERS};

use crate::look;

/// The index into `FW_ORDERS` after the effect at chain position `from` is dragged to `to`.
pub fn moved(order: usize, from: usize, to: usize) -> usize {
    let mut l = FW_ORDERS[order.min(5)].to_vec();
    let it = l.remove(from.min(2));
    l.insert(to.min(2), it);
    FW_ORDERS.iter().position(|o| o[..] == l[..]).unwrap_or(order)
}

pub fn view(ui: &mut egui::Ui, params: &[Param], values: &[f32], set: &mut Vec<(u32, f32)>) {
    let g = |id: u32| params.iter().position(|p| p.id == id).map_or(0.0, |i| values[i]);
    let order = g(FW_ORDER).round().max(0.0) as usize;
    let stages: [(&str, u32); 3] = [("Compressor", 1011), ("Fuzz", 1013), ("Wah", 1000)];
    let (area, _) = ui.allocate_exact_size(vec2(ui.available_width(), 64.0), Sense::hover());
    let tw = (area.width() / 3.0).min(190.0);
    let x0 = area.center().x - tw * 1.5;
    let mut mv: Option<(usize, usize)> = None;
    for (pos, st) in FW_ORDERS[order.min(5)].iter().enumerate() {
        let (name, on_id) = stages[*st as usize];
        let r = Rect::from_min_size(pos2(x0 + tw * pos as f32 + 4.0, area.min.y + 8.0), vec2(tw - 8.0, 44.0));
        let resp = ui.interact(r, ui.scope_id().with(("fw-tile", st)), Sense::click_and_drag()).on_hover_text("Drag horizontally to change the order; click to switch on or off");
        let on = g(on_id) >= 0.5;
        let mut draw = r;
        if resp.dragged()
            && let Some(pt) = resp.interact_pointer_pos()
        {
            draw = Rect::from_center_size(pos2(pt.x, r.center().y), r.size());
        }
        let p = ui.painter();
        p.rect_filled(draw, 6.0, if on { look::accent() } else { look::group_bg() });
        p.rect_stroke(draw, 6.0, Stroke::new(1.0, look::line()), egui::StrokeKind::Inside);
        p.text(draw.center(), Align2::CENTER_CENTER, name, look::semibold(13.0), if on { egui::Color32::WHITE } else { look::text() });
        p.text(pos2(draw.min.x + 8.0, draw.min.y + 8.0), Align2::LEFT_CENTER, (pos + 1).to_string(), look::regular(9.0), look::text_dim());
        if resp.drag_stopped()
            && let Some(pt) = resp.interact_pointer_pos()
        {
            let to = (((pt.x - x0) / tw).floor().max(0.0) as usize).min(2);
            if to != pos {
                mv = Some((pos, to));
            }
        } else if resp.clicked() {
            set.push((on_id, if on { 0.0 } else { 1.0 }));
        }
    }
    if let Some((from, to)) = mv {
        set.push((FW_ORDER, moved(order, from, to) as f32));
    }
    let ids: Vec<u32> = params.iter().map(|p| p.id).filter(|id| *id != FW_ORDER).collect();
    set.extend(crate::fxviews::rows(ui, params, values, &ids, "fw-rows"));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dragging_a_name_reorders_the_chain() {
        // Compressor, Fuzz, Wah: the Compressor dragged to the end gives Fuzz, Wah, Compressor
        assert_eq!(FW_ORDERS[moved(0, 0, 2)], [1, 2, 0]);
        assert_eq!(FW_ORDERS[moved(0, 2, 0)], [2, 0, 1]);
        assert_eq!(moved(3, 1, 1), 3);
    }
}
