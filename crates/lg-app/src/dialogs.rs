//! About, and the Settings window (settings.rs).

use crate::app::App;

pub fn show(app: &mut App, ctx: &egui::Context) {
    crate::settings::window(app, ctx);
    crate::keycmds::window(app, ctx);
    crate::envhub::frame(app, ctx);
    crate::envhub::windows(app, ctx);
    kn_ui::update::sheet(ctx);
    crate::soundimport::sheet(app, ctx);
    crate::substitution::sheet(app, ctx);
    crate::soundpacks::window(app, ctx);
    // (About, the Tuner, Quick Help, the navigation sheets: windows.rs)
    crate::windows::show(app, ctx);
}
