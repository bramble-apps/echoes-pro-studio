//! Floating windows never over the menu bar: Logic opens its floating windows (Step Editor,
//! Event Float, plug-in windows, dialogs…) inside the window's work area, below the title and
//! menu bar row. egui places a window without a position at the screen's top-left and keeps one
//! dragged anywhere, so after each frame any window whose top is above the work area's top is
//! moved down to it (its x and size kept).

use egui::{AreaState, LayerId, Order, Rect};

/// The top a window's rect may have: `min_y` or lower; returns how far to move it down.
pub fn push_down(r: Rect, min_y: f32) -> f32 {
    (min_y - r.min.y).max(0.0)
}

/// Moves every visible floating window (egui's middle layer) whose top is above `min_y` down
/// to it.
pub fn keep_below(ctx: &egui::Context, min_y: f32) {
    let layers: Vec<LayerId> = ctx.memory(|m| m.areas().visible_layer_ids().into_iter().filter(|l| l.order == Order::Middle).collect());
    for l in layers {
        let Some(r) = ctx.memory(|m| m.area_rect(l.id)) else { continue };
        let dy = push_down(r, min_y);
        if dy > 0.0 {
            let st = AreaState { pivot_pos: Some(r.min + egui::vec2(0.0, dy)), pivot: egui::Align2::LEFT_TOP, size: Some(r.size()), interactable: true, last_became_visible_at: None };
            ctx.memory_mut(|m| m.areas_mut().set_state(l, st));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{pos2, vec2};

    #[test]
    fn windows_above_the_work_area_move_down() {
        assert_eq!(push_down(Rect::from_min_size(pos2(40.0, 0.0), vec2(760.0, 360.0)), 30.0), 30.0);
        assert_eq!(push_down(Rect::from_min_size(pos2(40.0, 30.0), vec2(760.0, 360.0)), 30.0), 0.0);
        assert_eq!(push_down(Rect::from_min_size(pos2(40.0, 400.0), vec2(760.0, 360.0)), 30.0), 0.0);
    }
}
