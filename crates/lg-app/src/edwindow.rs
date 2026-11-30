//! The editors as separate windows (Logic's Window ▸ Open Piano Roll, Command-4, and Open Score
//! Editor, Command-5): a resizable window over the main window showing the Piano Roll (or the
//! Score Editor) of the selected region, as the editor pane at the bottom of the main window
//! does; the pane and the windows can be open together. The pane's Piano Roll can also be taken
//! out into a window with the pop-out button its window offers back ("Show in Main Window").

use std::sync::Mutex;

use crate::app::App;

// (Open Score Editor is scorewin.rs: several Score windows with their own view state)
pub const COMMANDS: &[&str] = &["Open Piano Roll…", "Open Piano Roll"];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    PianoRoll,
    Score,
    /// The Audio File Editor (Option-double-click on an audio region).
    AudioFile,
}

impl Kind {
    fn title(self) -> &'static str {
        match self {
            Kind::PianoRoll => "Piano Roll",
            Kind::Score => "Score",
            Kind::AudioFile => "Audio File Editor",
        }
    }
}

static OPEN: Mutex<Vec<Kind>> = Mutex::new(Vec::new());

fn open_list() -> std::sync::MutexGuard<'static, Vec<Kind>> {
    OPEN.lock().unwrap_or_else(|e| e.into_inner())
}

pub fn is_open(k: Kind) -> bool {
    open_list().contains(&k)
}

/// Opens (or brings back) the editor's window.
pub fn open(k: Kind) {
    let mut v = open_list();
    if !v.contains(&k) {
        v.push(k);
    }
}

pub fn close(k: Kind) {
    open_list().retain(|x| *x != k);
}

pub fn command(app: &mut App, name: &str) -> bool {
    let k = match name {
        "Open Piano Roll…" | "Open Piano Roll" => Kind::PianoRoll,
        // (Command-6: the Audio File Editor in its own window, for an audio region)
        "Open Audio File Editor…" | "Open Audio File Editor" if crate::audioedit::is_audio_region(app) => Kind::AudioFile,
        _ => return false,
    };
    // (the selected track's region when none is selected, as the pane)
    if app.selected_region.is_none() {
        app.selected_region = crate::edpane::shown_region(app);
    }
    open(k);
    true
}

/// The open editor windows (each frame).
pub fn windows(app: &mut App, ctx: &egui::Context) {
    let list: Vec<Kind> = open_list().clone();
    for k in list {
        let name = app.selected_region.and_then(|(t, r)| app.project.as_ref()?.tracks.get(t)?.regions.get(r)).map(|r| r.name.clone()).unwrap_or_default();
        let title = if name.is_empty() { k.title().to_string() } else { format!("{name} - {}", k.title()) };
        let mut keep = true;
        let mut to_pane = false;
        egui::Window::new(title)
            .id(egui::Id::new(("editor-window", k as u8)))
            .open(&mut keep)
            .resizable(true)
            .collapsible(false)
            .default_size([820.0, 420.0])
            .min_size([360.0, 200.0])
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    if ui.small_button("Show in Main Window").on_hover_text("Close this window and show the editor at the bottom of the main window").clicked() {
                        to_pane = true;
                    }
                });
                let (rect, _) = ui.allocate_exact_size(ui.available_size().max(egui::vec2(340.0, 160.0)), egui::Sense::hover());
                ui.push_id(("editor-window-body", k as u8), |ui| match k {
                    Kind::PianoRoll => crate::pianoroll::show(app, ui, rect),
                    Kind::Score => crate::score::show(app, ui, rect),
                    Kind::AudioFile => {
                        // (the File tab in this window; the pane keeps its own tab)
                        let back = app.audio_edit.tab;
                        app.audio_edit.tab = crate::audioedit::Tab::File;
                        crate::audioedit::show(app, ui, rect);
                        app.audio_edit.tab = back;
                    }
                });
            });
        if to_pane {
            close(k);
            crate::score::set_editor_tab(ctx, if k == Kind::Score { crate::score::EditorTab::Score } else { crate::score::EditorTab::PianoRoll });
            if k == Kind::AudioFile {
                app.audio_edit.tab = crate::audioedit::Tab::File;
            }
            app.bottom = crate::app::Bottom::PianoRoll;
        } else if !keep {
            close(k);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn command_4_opens_the_piano_roll_as_a_window() {
        let mut app = crate::tm::test_app();
        let pane = app.bottom == crate::app::Bottom::PianoRoll;
        assert!(command(&mut app, "Open Piano Roll…"));
        assert!(is_open(Kind::PianoRoll));
        assert_eq!(app.bottom == crate::app::Bottom::PianoRoll, pane, "the pane stays as it was");
        close(Kind::PianoRoll);
        assert!(!is_open(Kind::PianoRoll));
    }

    #[test]
    fn command_6_opens_the_audio_file_editor_window_for_audio_only() {
        let mut app = crate::tm::test_app();
        app.selected_region = None;
        app.selected_regions.clear();
        // (no audio region: not ours, the pane's command reports it)
        assert!(!command(&mut app, "Open Audio File Editor…"));
        assert!(!is_open(Kind::AudioFile));
    }
}
