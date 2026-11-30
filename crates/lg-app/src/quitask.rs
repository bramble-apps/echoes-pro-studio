//! Quitting asks to save first, as Logic's Save dialog does: Quit (⌘Q) and the window's close
//! button show "Do you want to save the changes…?" when the project has unsaved changes
//! (Save, Don't Save, Cancel); the project's own Close and New Alternative ask the same
//! question in projfile.rs.

use crate::app::App;
use crate::projfile::{needs_save_prompt, untitled, Ask};

pub const COMMANDS: &[&str] = &["Quit Bramble Studio"];

/// Quit: true when the Save question was put (the quit waits for the answer).
pub fn request(app: &mut App) -> bool {
    if app.pf.quit_ok || app.pf.ask.is_some() {
        return app.pf.ask.is_some();
    }
    if needs_save_prompt(app.dirty, app.file.is_some() || untitled(app), app.demo) {
        app.pf.ask = Some(Ask::Quit);
        return true;
    }
    false
}

/// The question was answered: the app quits now.
pub fn quit_now(app: &mut App) {
    app.pf.quit_ok = true;
    app.ctx.send_viewport_cmd(egui::ViewportCommand::Close);
}

/// Each frame: the window's close button asks first when there are unsaved changes.
pub fn frame(app: &mut App, ctx: &egui::Context) {
    if ctx.input(|i| i.viewport().close_requested()) && !app.pf.quit_ok && request(app) {
        ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quitting_with_unsaved_changes_asks_to_save() {
        let mut app = crate::tm::test_app();
        app.demo = false;
        app.dirty = true;
        assert!(request(&mut app));
        assert_eq!(app.pf.ask, Some(Ask::Quit));
    }

    #[test]
    fn quitting_a_saved_project_does_not_ask() {
        let mut app = crate::tm::test_app();
        app.dirty = false;
        assert!(!request(&mut app));
        assert!(app.pf.ask.is_none());
    }

    #[test]
    fn the_demo_song_never_asks() {
        let mut app = crate::tm::test_app();
        app.demo = true;
        app.dirty = true;
        assert!(!request(&mut app));
    }
}
