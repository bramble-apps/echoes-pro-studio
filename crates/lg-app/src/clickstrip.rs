//! The Click channel strip (Metronome project settings): a software instrument channel strip with
//! Klopfgeist loaded that sits right of the instrument strips in the Mixer and shows only in
//! the All view. Its fader is the metronome's Volume setting. The click is mixed after the
//! tracks, so soloing never silences it: the strip is solo safe and has no Solo button.

use crate::app::App;
use crate::look;
use egui::{pos2, vec2, Align2, Rect, Stroke};

pub const KEY_VOLUME: &str = "Metronome /  / Volume:";

/// The strip's name and the instrument loaded on it.
pub const NAME: &str = "Click";
pub const INSTRUMENT: &str = "Klopfgeist";

/// Whether the Mixer shows the strip: the All view only.
pub fn shown(view: crate::app::MixerView) -> bool {
    view == crate::app::MixerView::All
}

/// A fader position in dB, clamped to the Volume setting's range.
pub fn clamp_db(db: f32) -> f32 {
    db.clamp(-60.0, 6.0)
}

pub fn strip(app: &mut App, ui: &mut egui::Ui, r: Rect) {
    let p = ui.painter_at(r);
    p.rect_filled(r, 6.0, look::header_bg());
    p.rect_stroke(r, 6.0, Stroke::new(1.0, look::line()), egui::StrokeKind::Inside);
    let mut db = app.proj.num(KEY_VOLUME);
    let before = db;
    ui.scope_builder(egui::UiBuilder::new().max_rect(r.shrink2(vec2(5.0, 6.0))).layout(egui::Layout::top_down(egui::Align::Center)), |ui| {
        ui.spacing_mut().item_spacing = vec2(3.0, 4.0);
        ui.label(egui::RichText::new("Instrument").size(10.0).color(look::text_dim()));
        let slot = ui.add_sized([r.width() - 14.0, 20.0], egui::Button::new(egui::RichText::new(INSTRUMENT).size(11.0)));
        slot.on_hover_text("Click: a software instrument channel strip with Klopfgeist loaded");
        ui.add_space(4.0);
        ui.add(egui::Slider::new(&mut db, -60.0..=6.0).vertical().show_value(false).trailing_fill(true));
        ui.label(egui::RichText::new(format!("{db:.1} dB")).size(10.0));
        // solo safe: always, the lock in place of the Solo button
        ui.label(egui::RichText::new("Solo Safe").size(10.0).color(look::text_dim())).on_hover_text("The click stays audible when a track is soloed");
        ui.label(egui::RichText::new("Output: Stereo Out").size(10.0).color(look::text_dim()));
    });
    p.text(pos2(r.center().x, r.max.y - 12.0), Align2::CENTER_CENTER, NAME, look::semibold(12.0), look::text());
    let db = clamp_db(db);
    if (db - before).abs() > 1e-4 {
        crate::projsettings::set(&mut app.proj, KEY_VOLUME, &format!("{db:.1}"));
        crate::projsettings::apply(app);
        app.dirty = true;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_all_view_and_the_volume_range() {
        assert!(shown(crate::app::MixerView::All));
        assert!(!shown(crate::app::MixerView::Tracks) && !shown(crate::app::MixerView::Single));
        assert_eq!((clamp_db(-99.0), clamp_db(12.0), clamp_db(-3.0)), (-60.0, 6.0, -3.0));
        // the strip's fader is the metronome's Volume row, so the engine's click level follows it
        let mut v = crate::projsettings::Values::default();
        crate::projsettings::set(&mut v, KEY_VOLUME, "-12.0");
        assert_eq!(crate::projsettings::click_cfg(&v).volume_db, -12.0);
    }
}
