//! The control bar's Master Volume / Output Meter place (Logic: Customize Control Bar ▸ Modes
//! and Functions: a checkbox with a pop-up choosing Master Volume or Output Meter; unchecked,
//! neither shows).

use crate::app::App;
use crate::look;
use egui::{pos2, vec2, Align2, Color32, Rect};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct State {
    pub shown: bool,
    /// 0 Master Volume, 1 Output Meter.
    pub kind: u8,
}

impl Default for State {
    fn default() -> State {
        State { shown: true, kind: 0 }
    }
}

fn id() -> egui::Id {
    egui::Id::new("lg-ctrl-meter")
}

pub fn state(ctx: &egui::Context) -> State {
    ctx.data(|d| d.get_temp(id())).unwrap_or_default()
}

pub(crate) fn put(ctx: &egui::Context, s: State) {
    ctx.data_mut(|d| d.insert_temp(id(), s));
}

/// What the place shows: None, Some(0) the Master Volume slider, Some(1) the Output Meter.
pub fn showing(ctx: &egui::Context) -> Option<u8> {
    let s = state(ctx);
    s.shown.then_some(s.kind)
}

pub const KINDS: [&str; 2] = ["Master Volume", "Output Meter"];

/// The Customize Control Bar row: the checkbox and its pop-up.
pub fn customize(ui: &mut egui::Ui) {
    let mut s = state(ui.ctx());
    let before = s;
    ui.checkbox(&mut s.shown, "");
    ui.add_enabled_ui(s.shown, |ui| {
        egui::ComboBox::from_id_salt("cb-meter-kind").selected_text(KINDS[s.kind as usize]).show_ui(ui, |ui| {
            for (k, n) in KINDS.iter().enumerate() {
                ui.selectable_value(&mut s.kind, k as u8, *n);
            }
        });
    });
    if s != before {
        put(ui.ctx(), s);
    }
}

/// The meter's fill for a peak level (linear gain): the dB scale from −60 to +6 dB.
pub fn fill(level: f32) -> f32 {
    let db = 20.0 * level.max(1e-6).log10();
    ((db + 60.0) / 66.0).clamp(0.0, 1.0)
}

/// The Output Meter: the main output's level on a dark bar, green to yellow, red past 0 dB,
/// with the peak in dB at its right end.
pub fn draw(app: &mut App, ui: &mut egui::Ui, r: Rect) {
    // (the same groove and level as the Master Volume's, with the peak in dB at its right end)
    let groove = Rect::from_min_max(r.min, pos2(r.max.x - 40.0, r.max.y));
    crate::controlbar::level_groove(app, ui, groove);
    let level = app.engine.lock().map(|e| e.master_meter).unwrap_or(0.0).max(0.0);
    let db = 20.0 * level.max(1e-6).log10();
    let text = if db < -60.0 { "-∞".to_string() } else { format!("{db:.1}") };
    ui.painter().text(pos2(r.max.x, r.center().y), Align2::RIGHT_CENTER, text, look::regular(11.0), if db > 0.0 { look::record_red() } else { look::text() });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn meter_choice_and_scale() {
        let ctx = egui::Context::default();
        assert_eq!(showing(&ctx), Some(0));
        put(&ctx, State { shown: true, kind: 1 });
        assert_eq!(showing(&ctx), Some(1));
        put(&ctx, State { shown: false, kind: 1 });
        assert_eq!(showing(&ctx), None);
        assert_eq!(fill(0.0), 0.0);
        assert!((fill(1.0) - 60.0 / 66.0).abs() < 1e-4);
        assert_eq!(fill(4.0), 1.0);
    }
}
