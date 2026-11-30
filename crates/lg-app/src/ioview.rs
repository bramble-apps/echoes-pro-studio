//! The I/O utility's window (Utility > I/O, lg_fx::io_util): Output Volume and the Output pop-up
//! (the hardware output or pair), the Input pop-up and Input Volume, the Latency Detection (Ping)
//! button with the Latency Offset it fills in (editable), Dry/Wet, and, in stereo instances, the
//! Format buttons (Stereo / Mid/Side).

use crate::fxviews::{rows, Action, Live};
use lg_dsp::Param;
use lg_fx::io_util::*;

pub fn view(ui: &mut egui::Ui, params: &[Param], values: &[f32], live: &Live, slot: (usize, usize), set: &mut Vec<(u32, f32)>, act: &mut Option<Action>) {
    ui.add_space(6.0);
    set.extend(rows(ui, params, values, &[OUT_VOL, OUTPUT], "io-out"));
    ui.add_space(6.0);
    // (the Input pop-up only with an interface that has several inputs)
    let ins: &[u32] = if input_popup_shown() { &[INPUT, IN_VOL] } else { &[IN_VOL] };
    set.extend(rows(ui, params, values, ins, "io-in"));
    ui.add_space(6.0);
    let pinging = live.get("Pinging").unwrap_or(0.0) > 0.5;
    ui.horizontal(|ui| {
        let label = if pinging { "Pinging…" } else { "Latency Detection (Ping)" };
        if ui.add_enabled(!pinging, egui::Button::new(label)).on_hover_text("Sends a click out and measures how long it takes to come back in").clicked() {
            *act = Some(Action::Ping);
        }
        if live.get("Pings").unwrap_or(0.0) > 0.0 && live.get("Detected Latency").unwrap_or(0.0) < 0.0 {
            ui.label(egui::RichText::new("No signal came back").color(crate::look::text_dim()));
        }
    });
    set.extend(rows(ui, params, values, &[LATENCY, DRY_WET, FORMAT], "io-lat"));
    // a finished ping: its latency becomes the setting (saved with the project, undoable)
    if let Some(n) = picked_up(ui, slot, live) {
        set.push((LATENCY, n));
    }
}

/// The detected latency once per finished ping (none the first time the window sees the insert).
fn picked_up(ui: &egui::Ui, slot: (usize, usize), live: &Live) -> Option<f32> {
    let pings = live.get("Pings")?;
    let id = egui::Id::new(("io-pings", slot));
    let before: Option<f32> = ui.ctx().data(|d| d.get_temp(id));
    ui.ctx().data_mut(|d| d.insert_temp(id, pings));
    let det = live.get("Detected Latency").unwrap_or(-1.0);
    (before.is_some_and(|b| pings > b) && det >= 0.0).then_some(det)
}
