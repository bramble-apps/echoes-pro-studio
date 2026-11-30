//! A second Tracks area in a window of its own (Logic 13's Window ▸ Open Main Window, ⌘1; the
//! guide's "Open Tracks"): the same project and tracks, with its own scroll position, zoom and
//! folder level, so one window can show a folder's inside while the other shows the top level
//! (regions dragged from an open folder in one to the other leave the folder: the drop lands
//! on the window's level).

use std::sync::Mutex;

use crate::app::App;

pub const COMMANDS: &[&str] = &["Open Main Window"];

/// The view a Tracks area shows: horizontal scroll (bars), vertical scroll, bar width (zoom),
/// and the folder it is inside (a folder track's id).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct View {
    pub scroll_x: f32,
    pub scroll_y: f32,
    pub bar_w: f32,
    pub inside: Option<u64>,
}

/// The open extra main windows (each ⌘1 opens one more, as in Logic), with a running number
/// for their window ids.
static WINDOWS: Mutex<(u32, Vec<(u32, View)>)> = Mutex::new((0, Vec::new()));

fn windows() -> std::sync::MutexGuard<'static, (u32, Vec<(u32, View)>)> {
    WINDOWS.lock().unwrap_or_else(|e| e.into_inner())
}

/// The extra main windows' ids (for their window layers).
pub fn ids() -> Vec<u32> {
    windows().1.iter().map(|w| w.0).collect()
}

pub fn is_open() -> bool {
    !windows().1.is_empty()
}

/// How many extra main windows are open.
pub fn count() -> usize {
    windows().1.len()
}

/// Closes every extra main window.
pub fn close() {
    windows().1.clear();
}

fn current(app: &App) -> View {
    View { scroll_x: app.scroll_x, scroll_y: app.scroll_y, bar_w: app.bar_w, inside: app.ta.inside }
}

fn put(app: &mut App, v: View) {
    app.scroll_x = v.scroll_x;
    app.scroll_y = v.scroll_y;
    app.bar_w = v.bar_w;
    app.ta.inside = v.inside;
}

/// Runs `f` with the second window's view in place of the main one's, and keeps what `f` changed
/// in it (scrolling, zoom, going into a folder); the main window's view is untouched.
pub fn with_view<R>(app: &mut App, v: &mut View, f: impl FnOnce(&mut App) -> R) -> R {
    let main = current(app);
    let lanes = app.br.lanes;
    put(app, *v);
    let r = f(app);
    *v = current(app);
    put(app, main);
    app.br.lanes = lanes;
    r
}

pub fn command(app: &mut App, name: &str) -> bool {
    if name != "Open Main Window" && name != "Open Main Window…" {
        return false;
    }
    // (each opens as the main window shows it now; every one keeps its own view after that)
    let v = current(app);
    let mut w = windows();
    w.0 += 1;
    let n = w.0;
    w.1.push((n, v));
    true
}

/// The extra main windows (each frame).
pub fn window(app: &mut App, ctx: &egui::Context) {
    let list = windows().1.clone();
    for (i, (n, mut v)) in list.into_iter().enumerate() {
        let mut keep = true;
        let name = app.project.as_ref().map(|p| p.name.clone()).unwrap_or_else(|| "Untitled".into());
        let title = format!("{name} - Tracks ({})", i + 2);
        egui::Window::new(title)
            .id(egui::Id::new(("second-tracks-window", n)))
            .open(&mut keep)
            .resizable(true)
            .collapsible(false)
            .default_size([900.0, 460.0])
            .default_pos([60.0 + 24.0 * i as f32, 80.0 + 24.0 * i as f32])
            .min_size([420.0, 200.0])
            .show(ctx, |ui| {
                let (rect, _) = ui.allocate_exact_size(ui.available_size().max(egui::vec2(400.0, 180.0)), egui::Sense::hover());
                ui.push_id(("second-tracks-body", n), |ui| {
                    with_view(app, &mut v, |app| crate::tracks::show(app, ui, rect));
                });
            });
        let mut w = windows();
        if keep {
            if let Some(s) = w.1.iter_mut().find(|(m, _)| *m == n) {
                s.1 = v;
            }
        } else {
            w.1.retain(|(m, _)| *m != n);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn command_1_opens_a_second_tracks_area_with_its_own_view() {
        let mut app = crate::tm::test_app();
        close();
        assert!(command(&mut app, "Open Main Window"));
        assert!(is_open());
        let main = current(&app);
        let mut v = windows().1[0].1;
        // the second window scrolls, zooms and goes into a folder: the main view stays
        with_view(&mut app, &mut v, |app| {
            app.scroll_x = 12.0;
            app.bar_w *= 2.0;
            app.ta.inside = Some(77);
        });
        assert_eq!(current(&app), main);
        assert_eq!((v.scroll_x, v.inside), (12.0, Some(77)));
        assert_eq!(v.bar_w, main.bar_w * 2.0);
        // ⌘1 again opens another one, each with its own view
        assert!(command(&mut app, "Open Main Window…"));
        assert_eq!(count(), 2);
        close();
        assert!(!is_open());
    }
}
