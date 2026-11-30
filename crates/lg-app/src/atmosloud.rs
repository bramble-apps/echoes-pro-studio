//! The Spatial Audio loudness limit: the integrated loudness of a Spatial Audio mix should not
//! exceed -18 LUFS, so the Loudness Meter warns in a Spatial Audio project.

use eframe::egui::{self, Align2, Color32};

/// The limit, in LUFS.
pub const LIMIT: f32 = -18.0;

/// Whether this integrated loudness is over the limit in a Spatial Audio project.
pub fn over(integrated: f32, spatial: bool) -> bool {
    spatial && integrated.is_finite() && integrated > LIMIT
}

fn flag_id() -> egui::Id {
    egui::Id::new("studio-spatial-audio-project")
}

/// Records, once per frame, whether the open project is Spatial Audio (surround_ui::windows).
pub fn set_project(ctx: &egui::Context, spatial: bool) {
    ctx.data_mut(|d| d.insert_temp(flag_id(), spatial));
}

/// The Loudness Meter's warning line under the Integrated reading.
pub fn warn(ui: &egui::Ui, at: egui::Pos2, integrated: f32) {
    let spatial = ui.ctx().data(|d| d.get_temp::<bool>(flag_id())).unwrap_or(false);
    if over(integrated, spatial) {
        ui.painter().text(at, Align2::LEFT_TOP, "Over -18 LUFS: too loud for Spatial Audio", crate::look::regular(11.0), Color32::from_rgb(235, 150, 40));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn warns_above_minus_18_in_spatial_audio_only() {
        assert!(over(-14.0, true));
        assert!(!over(-18.0, true) && !over(-20.0, true));
        assert!(!over(-10.0, false));
        assert!(!over(f32::NEG_INFINITY, true));
    }
}
