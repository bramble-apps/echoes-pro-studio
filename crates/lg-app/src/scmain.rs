//! Smart Controls of a summing stack's main track while one of its subtracks is selected:
//! the Layout menu of a subtrack gets "Main Track Smart Controls"; choosing it shows the main
//! track's layout, and adjusting a control there focuses (selects) the main track.

use crate::app::App;
use crate::smartcontrols::View;

/// The summing stack main track over track `t` (None: not a summing stack subtrack).
pub fn main_track(app: &App, t: usize) -> Option<usize> {
    let p = app.project.as_ref()?;
    crate::stackbus::summing_parent(&p.tracks, t).filter(|m| *m != t)
}

/// The track whose Smart Controls show for the selected track `t`: its main track once
/// Main Track Smart Controls was chosen for it.
pub fn redirect(app: &App, t: usize) -> Option<usize> {
    (app.sc.main_for == Some(t)).then(|| main_track(app, t)).flatten()
}

/// The Layout menu's item (shown for a summing stack subtrack, or while its main track's
/// controls show). True when picked.
pub fn layout_item(app: &mut App, ui: &mut egui::Ui) -> bool {
    let Some(t) = app.selected_track else { return false };
    let Some(_) = main_track(app, t) else { return false };
    ui.separator();
    let on = app.sc.main_for == Some(t);
    if ui.add(egui::Button::selectable(on, "Main Track Smart Controls")).clicked() {
        app.sc.main_for = if on { None } else { Some(t) };
        return true;
    }
    false
}

/// A control moved on view `v`: shown for the main track from a subtrack, the main track
/// gets the focus.
pub fn adjusted(app: &mut App, v: View) {
    let Some(t) = app.selected_track else { return };
    if let (View::Track(m), Some(main)) = (v, redirect(app, t)) {
        if m == main {
            app.sc.main_for = None;
            app.selected_track = Some(main);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn subtrack_shows_and_focuses_the_main_track() {
        let mut app = crate::tm::test_app();
        let p = app.project.as_mut().unwrap();
        p.tracks.truncate(0);
        for n in ["Main", "Sub 1", "Sub 2"] {
            p.tracks.push(lg_core::Track::new(n, lg_core::TrackKind::Instrument));
        }
        p.tracks[0].extra.stack = Some(lg_core::arrange::Stack { kind: lg_core::arrange::StackKind::Summing, open: true });
        p.tracks[1].extra.depth = 1;
        p.tracks[2].extra.depth = 1;
        let m = main_track(&app, 2).expect("a summing stack subtrack");
        assert_eq!(m, 0);
        assert_eq!(main_track(&app, 0), None);
        app.selected_track = Some(2);
        assert_eq!(crate::smartcontrols::view(&app), Some(View::Track(2)));
        app.sc.main_for = Some(2);
        assert_eq!(crate::smartcontrols::view(&app), Some(View::Track(m)));
        adjusted(&mut app, View::Track(m));
        assert_eq!(app.selected_track, Some(m));
        assert_eq!(app.sc.main_for, None);
    }
}
