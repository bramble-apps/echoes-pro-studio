//! The Set Beats by Guide Region(s) dialog (Beats from Region): Note Value, the algorithm
//! (tolerate missing or additional events / use exactly all existing events) and Lock SMPTE
//! Position of the audio regions; the guide regions are the selected ones (MIDI notes, audio
//! transients). The mapping itself: lg-core/src/beatguide.rs.

use crate::app::App;
use lg_core::beatguide::{Algorithm, Guide, ALGORITHMS, NOTE_VALUES};

// ("Set Beats by Guide Region(s)…" is routed with "Beats from Region" in arranging.rs)
pub const COMMANDS: &[&str] = &[];

#[derive(Clone, Debug)]
pub struct Dlg {
    /// Index into NOTE_VALUES.
    pub note: usize,
    pub algorithm: Algorithm,
    pub lock_audio: bool,
}

impl Default for Dlg {
    fn default() -> Self {
        Dlg { note: 2, algorithm: Algorithm::Tolerant, lock_audio: false }
    }
}

impl Dlg {
    pub fn guide(&self) -> Guide {
        Guide { step: NOTE_VALUES[self.note.min(NOTE_VALUES.len() - 1)].1, algorithm: self.algorithm, lock_audio: self.lock_audio }
    }
}

/// Opens the dialog for the selected regions (when there are any with events).
pub fn open(app: &mut App) -> bool {
    if app.region_selection().is_empty() {
        if let Some(x) = app.selected_region {
            let _ = x;
        } else {
            return false;
        }
    }
    crate::beatmapping::analyze_transients(app);
    if app.bm.guide.is_none() {
        app.bm.guide = Some(Dlg::default());
    }
    true
}

/// OK: the beats are set (one undo step).
pub fn apply(app: &mut App, d: &Dlg) -> usize {
    let events: Vec<u32> = crate::beatmapping::guide_events(app);
    if events.is_empty() {
        app.tell("The guide regions have no notes or transients to map");
        return 0;
    }
    app.checkpoint("Beat Mapping");
    let g = d.guide();
    let n = app.project.as_mut().map_or(0, |p| lg_core::beatguide::set_beats(p, &events, &g));
    if n == 0 {
        app.tell("Beat mapping stopped: the tempo needed would be too low or too high");
    }
    app.after_edit();
    n
}

pub fn window(app: &mut App, ctx: &egui::Context) {
    let Some(mut d) = app.bm.guide.clone() else { return };
    let mut open = true;
    let (mut ok, mut cancel) = (false, false);
    egui::Window::new("Set Beats by Guide Region(s)").id(egui::Id::unique("beat-guide-dialog")).open(&mut open).collapsible(false).resizable(false).show(ctx, |ui| {
        ui.set_width(330.0);
        egui::Grid::new("beat-guide-grid").num_columns(2).spacing(egui::vec2(8.0, 8.0)).show(ui, |ui| {
            ui.label("Note Value:");
            egui::ComboBox::from_id_salt("beat-guide-note").width(90.0).selected_text(NOTE_VALUES[d.note.min(NOTE_VALUES.len() - 1)].0).show_ui(ui, |ui| {
                for (k, (n, _)) in NOTE_VALUES.iter().enumerate() {
                    ui.selectable_value(&mut d.note, k, *n);
                }
            });
            ui.end_row();
            ui.label("Algorithm:");
            ui.vertical(|ui| {
                for (a, name) in ALGORITHMS {
                    ui.radio_value(&mut d.algorithm, a, name);
                }
            });
            ui.end_row();
            ui.label("");
            ui.checkbox(&mut d.lock_audio, "Lock SMPTE Position of audio regions");
            ui.end_row();
        });
        ui.add_space(8.0);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui.add(egui::Button::new("OK").min_size(egui::vec2(70.0, 24.0))).clicked() || ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                ok = true;
            }
            if ui.add(egui::Button::new("Cancel").min_size(egui::vec2(70.0, 24.0))).clicked() {
                cancel = true;
            }
        });
    });
    if ok {
        apply(app, &d);
        app.bm.guide = None;
    } else if cancel || !open {
        app.bm.guide = None;
    } else {
        app.bm.guide = Some(d);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn note_value_sets_the_step() {
        assert_eq!(Dlg::default().guide().step, 960);
        assert_eq!(Dlg { note: 3, ..Default::default() }.guide().step, 480);
    }
}
