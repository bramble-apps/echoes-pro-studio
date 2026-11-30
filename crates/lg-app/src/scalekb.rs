//! A small one-octave keyboard that shows the notes of a scale (lit green) and reports which key
//! was clicked (EVOC 20 TrackOscillator's Root/Scale keyboard, Pitch Correction's keyboard).

use egui::{pos2, vec2, Color32, Rect, Sense};

use crate::look;

/// Draws the keyboard (`lit`: the scale's pitch classes from C; `root`: its root, outlined) and
/// returns the pitch class of a key clicked this frame.
pub fn keyboard(ui: &mut egui::Ui, salt: &str, lit: &[bool; 12], root: Option<usize>, h: f32) -> Option<usize> {
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width().min(420.0), h), Sense::hover());
    let p = ui.painter().clone();
    let ww = r.width() / 7.0;
    let mut keys: Vec<(usize, Rect)> = [0usize, 2, 4, 5, 7, 9, 11].iter().enumerate().map(|(i, pc)| (*pc, Rect::from_min_size(pos2(r.min.x + i as f32 * ww, r.min.y), vec2(ww - 1.0, r.height())))).collect();
    for (i, pc) in [1usize, 3, 6, 8, 10].iter().enumerate() {
        let at = [1.0, 2.0, 4.0, 5.0, 6.0][i];
        keys.push((*pc, Rect::from_min_size(pos2(r.min.x + at * ww - ww * 0.3, r.min.y), vec2(ww * 0.6, r.height() * 0.6))));
    }
    let mut clicked = None;
    for (pc, kr) in &keys {
        let black = [1, 3, 6, 8, 10].contains(pc);
        let mut fill = if black { Color32::from_gray(30) } else { Color32::from_gray(230) };
        if lit[*pc] {
            fill = look::mix(fill, Color32::from_rgb(0x4c, 0xd9, 0x64), 0.8);
        }
        p.rect_filled(*kr, 2.0, fill);
        if root == Some(*pc) {
            p.rect_stroke(*kr, 2.0, egui::Stroke::new(1.5, look::accent()), egui::StrokeKind::Inside);
        }
        if ui.interact(*kr, ui.scope_id().with((salt, *pc)), Sense::click()).clicked() {
            clicked = Some(*pc);
        }
    }
    clicked
}
