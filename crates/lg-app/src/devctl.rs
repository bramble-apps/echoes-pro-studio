//! The channel strip's Audio Device Controls row (Mixer ▸ Channel Strip Components ▸ Audio
//! Device Controls): on audio track strips, the Input Gain field (-12 to 12 dB; drag, or
//! double-click for 0) and the phase reverse button (Ø) — both act on the strip's input in the
//! engine. (Phantom power, low-cut and direct monitoring need an interface that reports them
//! to Logic; Studio's audio devices don't, so those buttons aren't drawn.)

use egui::{pos2, vec2, Align2, Color32, Rect, Sense, Stroke};

use crate::app::App;
use crate::look;

pub const RANGE: (f32, f32) = (-12.0, 12.0);

/// The Input Gain value a drag of `dy` points makes (up: more; 0.1 dB a point), in range.
pub fn dragged(gain: f32, dy: f32) -> f32 {
    ((gain - dy * 0.1) * 10.0).round() / 10.0
}

fn clamp(g: f32) -> f32 {
    g.clamp(RANGE.0, RANGE.1)
}

/// Sets track `t`'s input gain (dB, kept in range) as one undo step.
pub fn set_gain(app: &mut App, t: usize, db: f32, undo: bool) {
    if undo {
        app.checkpoint("Input Gain");
    }
    if let Some(s) = crate::tm::set_mut(app, t) {
        s.strip.input_gain = clamp(db);
    }
    app.load_engine();
}

/// Flips track `t`'s phase reverse (undoable).
pub fn toggle_phase(app: &mut App, t: usize) {
    app.checkpoint("Phase Reverse");
    if let Some(s) = crate::tm::set_mut(app, t) {
        s.strip.phase_invert = !s.strip.phase_invert;
    }
    app.load_engine();
}

/// Draws the row from `y` on strip `s` when the component is shown; returns the y after it.
pub fn row(app: &mut App, ui: &mut egui::Ui, p: &egui::Painter, r: Rect, y: f32, s: usize) -> f32 {
    if !crate::mixext::comp(app, "Audio Device Controls") {
        return y;
    }
    let audio = app.project.as_ref().and_then(|pr| pr.tracks.get(s)).is_some_and(|tr| tr.kind == lg_core::TrackKind::Audio);
    let h = 20.0;
    if !audio {
        // (other strips keep the row's room empty, so the strips stay aligned)
        return y + h + 4.0;
    }
    let (gain, phase) = crate::tm::set(app, s).map(|x| (x.strip.input_gain, x.strip.phase_invert)).unwrap_or_default();
    let field = Rect::from_min_size(pos2(r.min.x + 6.0, y), vec2(r.width() - 40.0, h));
    p.rect_filled(field, 3.0, look::lcd_bg());
    p.text(field.center(), Align2::CENTER_CENTER, format!("{gain:+.1} dB"), look::regular(10.0), if gain == 0.0 { look::text_dim() } else { look::text() });
    let resp = ui.interact(field, ui.scope_id().with(("input-gain", s)), Sense::click_and_drag()).on_hover_text("Input Gain (-12 to 12 dB; double-click: 0 dB)");
    if resp.drag_started() {
        app.checkpoint("Input Gain");
    }
    if resp.dragged() {
        let ng = clamp(dragged(gain, resp.drag_delta().y));
        if ng != gain {
            set_gain(app, s, ng, false);
        }
    }
    if resp.double_clicked() {
        set_gain(app, s, 0.0, true);
    }
    let b = Rect::from_min_size(pos2(field.max.x + 4.0, y), vec2(26.0, h));
    let on_col = Color32::from_rgb(0x39, 0x7b, 0xf7);
    p.rect_filled(b, 3.0, if phase { on_col } else { look::lcd_bg() });
    p.rect_stroke(b, 3.0, Stroke::new(1.0, look::line()), egui::StrokeKind::Inside);
    p.text(b.center(), Align2::CENTER_CENTER, "Ø", look::regular(12.0), if phase { Color32::WHITE } else { look::text() });
    if ui.interact(b, ui.scope_id().with(("phase", s)), Sense::click()).on_hover_text("Phase Reverse").clicked() {
        toggle_phase(app, s);
    }
    y + h + 4.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn input_gain_stays_in_range_and_undoes() {
        let mut app = crate::tm::test_app();
        set_gain(&mut app, 0, 20.0, true);
        assert_eq!(crate::tm::set(&app, 0).unwrap().strip.input_gain, 12.0);
        set_gain(&mut app, 0, -30.0, true);
        assert_eq!(crate::tm::set(&app, 0).unwrap().strip.input_gain, -12.0);
        app.undo();
        assert_eq!(crate::tm::set(&app, 0).unwrap().strip.input_gain, 12.0);
        assert!((dragged(0.0, -10.0) - 1.0).abs() < 1e-4, "up 10 points: +1 dB");
        toggle_phase(&mut app, 0);
        assert!(crate::tm::set(&app, 0).unwrap().strip.phase_invert);
    }
}
