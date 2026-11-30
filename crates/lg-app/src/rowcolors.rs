//! The Step Sequencer's row colours, as Logic's: View ▸ Show Row Colors opens a colour palette
//! (the track Color palette's colours); a click on a colour colours the selected rows (their
//! steps, with Set Step Color ▸ By Row); Hide Row Colors closes it, and Revert to Default Row
//! Colors gives the selected rows their own colours back. Row colours are saved with the pattern.

use std::sync::atomic::{AtomicBool, Ordering};

use egui::{vec2, Color32, Sense, Stroke};
use lg_core::trackmix::{self, PALETTE_COLS, PALETTE_ROWS};

use crate::app::App;

pub const COMMANDS: &[&str] = &["Show Row Colors", "Hide Row Colors", "Revert to Default Row Colors"];

static SHOWN: AtomicBool = AtomicBool::new(false);

pub fn shown() -> bool {
    SHOWN.load(Ordering::Relaxed)
}

/// A row's own colour (a palette index), if it has one.
pub fn color(k: Option<u8>) -> Option<Color32> {
    k.map(|k| {
        let [r, g, b] = trackmix::palette(k);
        Color32::from_rgb(r, g, b)
    })
}

/// View ▸ Show Row Colors reads Hide Row Colors while the palette is open.
pub fn menu_label(label: &str) -> Option<String> {
    (label == "Show Row Colors" && shown()).then(|| "Hide Row Colors".to_string())
}

pub fn command(app: &mut App, ctx: &egui::Context, name: &str) -> bool {
    match name {
        "Show Row Colors" => SHOWN.store(!shown(), Ordering::Relaxed),
        "Hide Row Colors" => SHOWN.store(false, Ordering::Relaxed),
        "Revert to Default Row Colors" => return crate::stepseq::color_rows(app, ctx, None),
        _ => return false,
    }
    true
}

/// The palette window (while shown).
pub fn window(app: &mut App, ctx: &egui::Context) {
    if !shown() {
        return;
    }
    let mut open = true;
    let mut pick = None;
    egui::Window::new("Row Colors").id(egui::Id::new("lg-ss-row-colors")).open(&mut open).resizable(false).collapsible(false).show(ctx, |ui| {
        let sz = 18.0;
        for row in 0..PALETTE_ROWS {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing = vec2(2.0, 2.0);
                for col in 0..PALETTE_COLS {
                    let k = (row * PALETTE_COLS + col) as u8;
                    let (r, resp) = ui.allocate_exact_size(vec2(sz, sz), Sense::click());
                    ui.painter().rect_filled(r, 2.0, color(Some(k)).unwrap_or_default());
                    if resp.hovered() {
                        ui.painter().rect_stroke(r, 2.0, Stroke::new(1.5, Color32::WHITE), egui::StrokeKind::Inside);
                    }
                    if resp.clicked() {
                        pick = Some(k);
                    }
                }
            });
        }
    });
    if !open {
        SHOWN.store(false, Ordering::Relaxed);
    }
    if let Some(k) = pick {
        crate::stepseq::color_rows(app, ctx, Some(k));
    }
}
