//! Window ▸ Open Transport Float (Logic's floating Transport window): a small window, kept above
//! the main window, with the position (bars and time) and the transport buttons Go to Beginning,
//! Rewind, Forward, Stop, Play, Record and Cycle. It runs the same commands as the control bar.

use std::sync::atomic::{AtomicBool, Ordering};

use egui::{vec2, Align2, Color32, Sense};

use crate::app::App;
use crate::glyphs::{ph, ph_fill};
use crate::look;

pub const COMMANDS: &[&str] = &["Open Transport Float", "Open Transport Float…", "Show/Hide Transport Float"];

static OPEN: AtomicBool = AtomicBool::new(false);

/// The buttons: (icon, command, tooltip).
pub const BUTTONS: [(&str, &str, &str); 7] = [
    (ph_fill::SKIP_BACK, "Go to Beginning", "Go to Beginning"),
    (ph_fill::REWIND, "Rewind", "Rewind"),
    (ph_fill::FAST_FORWARD, "Forward", "Forward"),
    (ph_fill::STOP, "Stop", "Stop"),
    (ph_fill::PLAY, "Play", "Play"),
    (ph_fill::CIRCLE, "Record", "Record"),
    (ph::REPEAT, "Toggle Cycle Mode", "Cycle"),
];

pub fn is_open() -> bool {
    OPEN.load(Ordering::Relaxed)
}

pub fn command(_app: &mut App, name: &str) -> bool {
    match name {
        "Open Transport Float" | "Open Transport Float…" => OPEN.store(true, Ordering::Relaxed),
        "Show/Hide Transport Float" => {
            OPEN.fetch_xor(true, Ordering::Relaxed);
        }
        _ => return false,
    }
    true
}

/// The window (each frame).
pub fn window(app: &mut App, ctx: &egui::Context) {
    if !is_open() {
        return;
    }
    let mut open = true;
    let sig = app.project.as_ref().map_or((4, 4), |p| p.signature);
    let bars = crate::lcdcustom::bars_text(app.position(), sig, 240);
    let time = crate::prefs::time_text(&app.logic_settings, &app.proj, app.seconds_at(app.position()));
    let mut run: Option<&str> = None;
    egui::Window::new("Transport").id(egui::Id::new("lg-transport-float")).open(&mut open).collapsible(false).resizable(false).default_pos(ctx.content_rect().center()).show(ctx, |ui| {
        let (r, _) = ui.allocate_exact_size(vec2(300.0, 34.0), Sense::hover());
        let p = ui.painter();
        p.rect_filled(r, 4.0, look::lcd_bg());
        p.text(r.left_center() + vec2(10.0, 0.0), Align2::LEFT_CENTER, &bars, egui::FontId::monospace(16.0), look::lcd_text());
        p.text(r.right_center() - vec2(10.0, 0.0), Align2::RIGHT_CENTER, &time, egui::FontId::monospace(12.0), look::lcd_dim());
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            for (icon, cmd, tip) in BUTTONS {
                let on = match cmd {
                    "Play" => app.playing(),
                    "Record" => app.recording(),
                    "Toggle Cycle Mode" => app.cycle_on(),
                    _ => false,
                };
                let (br, resp) = ui.allocate_exact_size(vec2(38.0, 26.0), Sense::click());
                let bg = if on { look::button_on() } else if resp.hovered() { look::group_bg().gamma_multiply(1.4) } else { look::group_bg() };
                ui.painter().rect_filled(br, 5.0, bg);
                let c = match cmd {
                    "Record" => look::record_red(),
                    "Play" if on => Color32::from_rgb(0x4c, 0xd9, 0x64),
                    "Toggle Cycle Mode" if on => look::cycle(),
                    _ => look::text(),
                };
                crate::glyphs::paint(ui.painter(), br, icon, 15.0, c);
                if resp.on_hover_text(tip).clicked() {
                    run = Some(cmd);
                }
            }
        });
    });
    if !open {
        OPEN.store(false, Ordering::Relaxed);
    }
    if let Some(c) = run {
        app.key_command(ctx, c);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn open_and_toggle() {
        let mut app = crate::tm::test_app();
        assert!(command(&mut app, "Open Transport Float"));
        assert!(is_open());
        command(&mut app, "Show/Hide Transport Float");
        assert!(!is_open());
        assert!(!command(&mut app, "Play"));
    }
}
