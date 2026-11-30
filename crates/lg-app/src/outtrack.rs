//! The Output track, as Logic's: Track ▸ Show Output Track (Show/Hide Output Track, ⇧⌘M) adds a
//! track for the Stereo Out under the last track of the Tracks area; its header has the
//! output's name and a volume slider (the Stereo Out fader, an undoable Mixer edit).

use std::sync::atomic::{AtomicBool, Ordering};

use egui::{pos2, vec2, Align2, Color32, Rect, Sense, Stroke};

use crate::app::App;
use crate::look;

pub const COMMANDS: &[&str] = &["Show/Hide Output Track", "Show Output Track", "Hide Output Track"];

static SHOWN: AtomicBool = AtomicBool::new(false);

pub fn shown() -> bool {
    SHOWN.load(Ordering::Relaxed)
}

/// The Output track's height in the Tracks area.
pub const ROW_H: f32 = 56.0;

pub fn command(name: &str) -> bool {
    match name {
        "Show/Hide Output Track" => SHOWN.store(!shown(), Ordering::Relaxed),
        "Show Output Track" => SHOWN.store(true, Ordering::Relaxed),
        "Hide Output Track" => SHOWN.store(false, Ordering::Relaxed),
        _ => return false,
    }
    true
}

pub fn checked(label: &str) -> Option<bool> {
    (label == "Show/Hide Output Track" || label == "Show Output Track").then(shown)
}

/// The slider's position (0..1) for a level in dB, and back (the track headers' scale).
pub fn frac(db: f32) -> f32 {
    crate::tracks::db_to_frac(db)
}

/// Draws the Output track: `header` is its header rectangle, `lane` its lane.
pub fn draw(app: &mut App, ui: &mut egui::Ui, header: Rect, lane: Rect) {
    if !shown() {
        return;
    }
    let p = ui.painter();
    p.rect_filled(header, 0.0, look::ta_header());
    p.rect_filled(lane, 0.0, look::group_bg().gamma_multiply(0.5));
    p.hline(header.x_range(), header.max.y, Stroke::new(1.0, look::line()));
    p.text(pos2(header.min.x + 46.0, header.min.y + 16.0), Align2::LEFT_CENTER, "Stereo Out", look::regular(13.0), look::text());
    crate::glyphs::paint(p, Rect::from_min_size(header.min + vec2(10.0, 12.0), vec2(26.0, 26.0)), crate::glyphs::ph::SPEAKER_HIGH, 20.0, look::text_dim());
    // the volume slider (the Stereo Out fader)
    let vr = Rect::from_min_size(pos2(header.min.x + 46.0, header.min.y + 30.0), vec2((header.width() - 70.0).max(60.0), 16.0));
    let db = crate::outstrips::stereo_db(app);
    let f = frac(db);
    p.rect_filled(Rect::from_center_size(vr.center(), vec2(vr.width() - 20.0, 4.0)), 2.0, look::lcd_bg());
    let knob = pos2(vr.min.x + 10.0 + (vr.width() - 20.0) * f, vr.center().y);
    p.circle_filled(knob, 7.0, Color32::from_gray(0xd8));
    let resp = ui.interact(vr, ui.scope_id().with("output-track-vol"), Sense::click_and_drag()).on_hover_text(format!("Stereo Out: {db:.1} dB"));
    if resp.drag_started() || resp.clicked() {
        app.checkpoint("Volume");
    }
    if let (true, Some(pp)) = (resp.dragged() || resp.clicked(), resp.interact_pointer_pos()) {
        let v = crate::tracks::frac_to_db(((pp.x - vr.min.x - 10.0) / (vr.width() - 20.0)).clamp(0.0, 1.0));
        crate::outstrips::set_stereo_db(app, v);
    }
    if resp.double_clicked() {
        crate::outstrips::set_stereo_db(app, 0.0);
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn output_track_toggles() {
        assert!(super::command("Show Output Track"));
        assert_eq!(super::checked("Show/Hide Output Track"), Some(true));
        assert!(super::command("Show/Hide Output Track"));
        assert!(!super::shown());
        assert!(!super::command("Mute"));
    }
}
