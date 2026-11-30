//! Customize Control Bar ▸ Modes and Functions: the Pre-Fader Metering button (toggles the
//! mixer's pre-fader meters) and the Low Latency Monitoring Mode button (hidden by default).

use egui::{Rect, Sense};

use crate::app::App;

/// Studio ships no extra commands from here (the buttons run existing ones).
pub const COMMANDS: &[&str] = &[];

/// Which of the two buttons the bar shows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Show {
    pub pre_fader: bool,
    /// Low Latency Monitoring Mode: hidden until ticked.
    pub low_latency: bool,
}

fn id() -> egui::Id {
    egui::Id::new("cbextra-show")
}

pub fn show(ctx: &egui::Context) -> Show {
    ctx.data(|d| d.get_temp::<Show>(id())).unwrap_or_default()
}

pub(crate) fn set(ctx: &egui::Context, s: Show) {
    ctx.data_mut(|d| d.insert_temp(id(), s));
}

/// The two Customize Control Bar checkboxes.
pub fn customize(ui: &mut egui::Ui) {
    let mut s = show(ui.ctx());
    let a = ui.checkbox(&mut s.pre_fader, "Pre-Fader Metering").changed();
    let b = ui.checkbox(&mut s.low_latency, "Low Latency Mode").changed();
    if a || b {
        ui.ctx().data_mut(|d| d.insert_temp(id(), s));
    }
}

/// The Pre-Fader Metering button: its rect `r`; a click flips the mixer's pre-fader meters.
pub fn pre_fader_button(app: &mut App, ui: &mut egui::Ui, r: Rect) {
    let on = app.mix.pre_fader_meters;
    let resp = ui.interact(r, ui.scope_id().with("cb-prefader"), Sense::click()).on_hover_text("Pre-Fader Metering");
    // (Logic's lit view toggles: the grey 32 × 28 pill, the capsule's press)
    let col = crate::controlbar::mode_pill(ui, &resp, r, on);
    crate::glyphs::paint(&crate::controlbar::painter(ui), r, crate::glyphs::ph::GAUGE, 17.0, col);
    if resp.clicked() {
        app.mix.pre_fader_meters = !app.mix.pre_fader_meters;
        app.sync_mix();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn low_latency_button_is_hidden_by_default() {
        let ctx = egui::Context::default();
        assert_eq!(show(&ctx), Show { pre_fader: false, low_latency: false });
        ctx.data_mut(|d| d.insert_temp(id(), Show { pre_fader: true, low_latency: false }));
        assert!(show(&ctx).pre_fader && !show(&ctx).low_latency);
    }
}
