//! Spot Erase (Logic Pro 13, "Spot erase software instrument recordings"): the toolbar's Spot
//! Erase button or its key command turns it on and opens a small floating window with a
//! flashing red icon. While it is on, holding a note during playback or recording deletes that
//! note from the regions on the selected track as the playhead passes over it. Closing the
//! window or choosing Spot Erase again turns it off. Its remote key (as Note Repeat's): with the
//! On/Off button off (the default) Spot Erase works while the window is open; on, only while
//! the remote key is held.

use crate::app::App;
use crate::glyphs;

pub const COMMANDS: &[&str] = &["Spot Erase"];

#[derive(Clone, Debug)]
struct State {
    open: bool,
    /// The remote key's On/Off button and its pitch.
    remote_on: bool,
    remote_key: u8,
    /// The playhead last frame (ticks); an undo step made for this pass yet.
    last: Option<u32>,
    stepped: bool,
}

impl Default for State {
    fn default() -> Self {
        State { open: false, remote_on: false, remote_key: 24, last: None, stepped: false }
    }
}

fn id() -> egui::Id {
    egui::Id::new("lg-spot-erase")
}

fn with<R>(ctx: &egui::Context, f: impl FnOnce(&mut State) -> R) -> R {
    ctx.data_mut(|d| f(d.get_temp_mut_or_default::<State>(id())))
}

pub fn active(ctx: &egui::Context) -> bool {
    with(ctx, |s| s.open)
}

pub fn command(_app: &mut App, ctx: &egui::Context, name: &str) -> bool {
    if name != "Spot Erase" {
        return false;
    }
    with(ctx, |s| {
        s.open = !s.open;
        s.last = None;
        s.stepped = false;
    });
    true
}

/// Notes erased from `notes`: those of `pitches` starting in `from..to` (ticks).
pub fn erase(notes: &mut Vec<lg_core::events::Note>, pitches: &[u8], from: u32, to: u32) -> usize {
    let n = notes.len();
    notes.retain(|x| !(pitches.contains(&x.pitch) && x.pos >= from && x.pos < to));
    n - notes.len()
}

/// Whether a remote-keyed function works now: always with the On/Off button off; with it on,
/// only while the remote key is held.
pub fn remote_allows(remote_on: bool, remote_key: u8, held: &[u8]) -> bool {
    !remote_on || held.contains(&remote_key)
}

/// Each frame: the held notes erased where the playhead passed.
pub fn frame(app: &mut App, ctx: &egui::Context) {
    let s = with(ctx, |s| s.clone());
    if !s.open {
        return;
    }
    ctx.request_repaint_after(std::time::Duration::from_millis(250));
    let pos = app.position().max(0.0) as u32;
    let held: Vec<u8> = app.live.held.keys().copied().collect();
    let pitches: Vec<u8> = held.iter().copied().filter(|&p| !(s.remote_on && p == s.remote_key)).collect();
    let rolling = app.playing() || app.recording();
    let from = s.last.unwrap_or(pos);
    with(ctx, |st| st.last = Some(pos));
    if !rolling || pitches.is_empty() || !remote_allows(s.remote_on, s.remote_key, &held) || pos <= from {
        if pitches.is_empty() {
            with(ctx, |st| st.stepped = false);
        }
        return;
    }
    let Some(t) = app.selected_track else { return };
    let hits = app.project.as_ref().and_then(|p| p.tracks.get(t)).is_some_and(|tr| tr.regions.iter().any(|r| r.notes.iter().any(|n| pitches.contains(&n.pitch) && n.pos >= from && n.pos < pos)));
    if !hits {
        return;
    }
    if !s.stepped {
        app.checkpoint("Spot Erase");
        with(ctx, |st| st.stepped = true);
    }
    if let Some(tr) = app.project.as_mut().and_then(|p| p.tracks.get_mut(t)) {
        for r in tr.regions.iter_mut() {
            erase(&mut r.notes, &pitches, from, pos);
        }
    }
    app.load_engine();
}

/// The floating Spot Erase window: the flashing red icon, the remote key and its On/Off button.
pub fn window(_app: &mut App, ctx: &egui::Context) {
    let mut s = with(ctx, |s| s.clone());
    if !s.open {
        return;
    }
    let mut open = true;
    let flash = (ctx.input(|i| i.time) * 2.0) as i64 % 2 == 0;
    egui::Window::new("Spot Erase").open(&mut open).collapsible(false).resizable(false).default_width(200.0).show(ctx, |ui| {
        ui.horizontal(|ui| {
            let (r, _) = ui.allocate_exact_size(egui::vec2(28.0, 28.0), egui::Sense::hover());
            let col = if flash { egui::Color32::from_rgb(0xf0, 0x3a, 0x3a) } else { egui::Color32::from_rgb(0x7a, 0x22, 0x22) };
            glyphs::paint(ui.painter(), r, glyphs::ph_fill::ERASER, 24.0, col);
            ui.label("Hold a note while playing to erase it");
        });
        ui.separator();
        ui.horizontal(|ui| {
            ui.label("Remote key:");
            ui.add(egui::DragValue::new(&mut s.remote_key).range(0..=127).custom_formatter(|v, _| crate::app::note_name(v as u8)));
            let on = s.remote_on;
            if ui.add(egui::Button::selectable(on, if on { "On" } else { "Off" })).on_hover_text("On: Spot Erase works only while the remote key is held").clicked() {
                s.remote_on = !on;
            }
        });
    });
    if !open {
        s.open = false;
    }
    with(ctx, |st| {
        st.open = s.open;
        st.remote_on = s.remote_on;
        st.remote_key = s.remote_key;
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use lg_core::events::Note;

    #[test]
    fn erases_held_pitches_where_the_playhead_passed() {
        let n = |p: u8, pos: u32| Note { channel: 0, pitch: p, velocity: 90, pos, len: 100, muted: false };
        let mut v = vec![n(60, 0), n(60, 500), n(62, 500), n(60, 1500)];
        assert_eq!(erase(&mut v, &[60], 400, 1000), 1);
        assert_eq!(v.len(), 3);
        assert!(v.iter().any(|x| x.pitch == 62 && x.pos == 500), "other pitches stay");
        assert!(remote_allows(false, 24, &[]));
        assert!(!remote_allows(true, 24, &[60]));
        assert!(remote_allows(true, 24, &[24, 60]));
    }

    #[test]
    fn the_command_toggles_the_window() {
        let mut app = crate::tm::test_app();
        let ctx = app.ctx.clone();
        assert!(!active(&ctx));
        assert!(command(&mut app, &ctx, "Spot Erase"));
        assert!(active(&ctx));
        assert!(command(&mut app, &ctx, "Spot Erase"));
        assert!(!active(&ctx));
    }
}
