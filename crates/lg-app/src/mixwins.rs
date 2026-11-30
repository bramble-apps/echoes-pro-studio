//! Mixer windows (Window ▸ Open Mixer, Ctrl+2): each opens a separate Mixer window beside the
//! main window's Mixer pane. Several can be open at once, and each keeps its own view mode
//! (Single / Tracks / All), strip type filters, Wide / Narrow strips, Long Faders and scroll:
//! while a window draws, its own settings stand in for the Mixer's, and its changes stay with it.
//! (The channel strips themselves are the same everywhere: the project's.)

use std::collections::HashSet;

use crate::app::{App, MixerView};
use crate::mixstate::Kind;

pub const COMMANDS: &[&str] = &["Open Mixer", "Open Mixer…"];

/// One Mixer window's own view settings.
#[derive(Clone, Debug, PartialEq)]
pub struct Inst {
    pub id: u32,
    pub view: MixerView,
    pub hidden: HashSet<Kind>,
    pub narrow: bool,
    pub long_faders: bool,
    pub scroll: f32,
}

#[derive(Default)]
pub struct State {
    pub list: Vec<Inst>,
    next: u32,
}

/// Open Mixer: a new Mixer window, starting from the Mixer pane's view settings.
pub fn open(app: &mut App) -> u32 {
    app.mixwins.next += 1;
    let id = app.mixwins.next;
    let inst = Inst { id, view: app.mixer_view, hidden: app.mix.hidden.clone(), narrow: app.mix.narrow, long_faders: app.tm.mx.long_faders, scroll: 0.0 };
    app.mixwins.list.push(inst);
    id
}

/// Swaps a window's view settings with the Mixer's (call twice: in, then back out).
fn swap(app: &mut App, inst: &mut Inst) {
    std::mem::swap(&mut app.mixer_view, &mut inst.view);
    std::mem::swap(&mut app.mix.hidden, &mut inst.hidden);
    std::mem::swap(&mut app.mix.narrow, &mut inst.narrow);
    std::mem::swap(&mut app.tm.mx.long_faders, &mut inst.long_faders);
    std::mem::swap(&mut app.mix.scroll, &mut inst.scroll);
}

/// Runs `f` with window `k`'s view settings in place of the Mixer's; what `f` changes in them
/// stays with the window, the Mixer pane's own settings come back untouched.
pub fn with_inst<R>(app: &mut App, k: usize, f: impl FnOnce(&mut App) -> R) -> Option<R> {
    let mut inst = app.mixwins.list.get(k)?.clone();
    let pane_h = app.mixer_h;
    swap(app, &mut inst);
    let r = f(app);
    swap(app, &mut inst);
    // (Long Faders in a window makes that window taller, not the main window's pane)
    app.mixer_h = pane_h;
    if let Some(slot) = app.mixwins.list.get_mut(k) {
        *slot = inst;
    }
    Some(r)
}

/// The open Mixer windows.
pub fn windows(app: &mut App, ctx: &egui::Context) {
    let title = app.project.as_ref().map(|p| p.name.clone()).unwrap_or_default();
    let mut k = 0;
    while k < app.mixwins.list.len() {
        let (id, long) = (app.mixwins.list[k].id, app.mixwins.list[k].long_faders);
        let mut open = true;
        let h = if long { 620.0 } else { 480.0 };
        egui::Window::new(format!("{title} - Mixer"))
            .id(egui::Id::new(("mixer-window", id)))
            .open(&mut open)
            .default_size([960.0, h])
            .min_height(h)
            .resizable(true)
            .show(ctx, |ui| {
                let area = ui.available_rect_before_wrap();
                ui.allocate_rect(area, egui::Sense::hover());
                with_inst(app, k, |app| crate::mixer::show(app, ui, area));
            });
        if open {
            k += 1;
        } else {
            app.mixwins.list.remove(k);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_mixer_window_keeps_its_own_view() {
        let mut app = crate::tm::test_app();
        app.mixer_view = MixerView::Tracks;
        open(&mut app);
        open(&mut app);
        assert_eq!(app.mixwins.list.len(), 2, "several at once");
        let h = app.mixer_h;
        // the first window: All, audio strips filtered out, Long Faders
        with_inst(&mut app, 0, |app| {
            app.mixer_view = MixerView::All;
            app.mix.hidden.insert(Kind::Audio);
            app.tm.mx.long_faders = true;
            app.mixer_h += 140.0;
        });
        // the second: Single
        with_inst(&mut app, 1, |app| app.mixer_view = MixerView::Single);
        assert_eq!(app.mixer_view, MixerView::Tracks, "the pane keeps its mode");
        assert!(!app.mix.hidden.contains(&Kind::Audio) && !app.tm.mx.long_faders);
        assert_eq!(app.mixer_h, h, "the pane's height is not touched");
        let (a, b) = (&app.mixwins.list[0], &app.mixwins.list[1]);
        assert_eq!((a.view, b.view), (MixerView::All, MixerView::Single));
        assert!(a.hidden.contains(&Kind::Audio) && a.long_faders && !b.long_faders);
        with_inst(&mut app, 0, |app| assert_eq!(app.mixer_view, MixerView::All));
    }
}
