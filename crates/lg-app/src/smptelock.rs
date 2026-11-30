//! Lock SMPTE Position everywhere events are edited: locked regions (Tracks area, Region
//! inspector) and locked events (Event List, Piano Roll Functions menu, Step Editor Functions
//! menu) keep their absolute time when the tempo changes; lg-core smptelock.rs does the work.

#[allow(unused_imports)]
use crate::menuscroll::{PopupFit as _, ResponseFit as _, UiFit as _};
use crate::app::App;
use lg_core::timeline::Map;

pub const COMMANDS: &[&str] = &["Lock SMPTE Position", "Unlock SMPTE Position"];

fn last_id() -> egui::Id {
    egui::Id::unique("smptelock-last-map")
}

/// Every frame: after a tempo change the locked items go back to their times; new locks take
/// their times.
pub fn frame(app: &mut App, ctx: &egui::Context) {
    let Some(p) = app.project.as_mut() else { return };
    let m = Map::of(p);
    let last: Option<Map> = ctx.data(|d| d.get_temp(last_id()));
    let mut moved = false;
    if last.as_ref().is_some_and(|l| *l != m) {
        moved = lg_core::smptelock::relock(p, &m);
    }
    if last.as_ref() != Some(&m) {
        ctx.data_mut(|d| d.insert_temp(last_id(), m.clone()));
    }
    lg_core::smptelock::note(p, &m);
    if moved {
        app.load_engine();
    }
}

/// The lock key of note `i` in a region (as the Event List's).
fn note_key(rg: &lg_core::Region, i: usize) -> Option<(u32, u8, u8)> {
    rg.notes.get(i).map(|n| (n.pos.saturating_sub(rg.start), 0x90, n.pitch))
}

fn set_keys(app: &mut App, t: usize, r: usize, keys: Vec<(u32, u8, u8)>, on: bool) {
    app.checkpoint(if on { "Lock SMPTE Position" } else { "Unlock SMPTE Position" });
    if let Some(rg) = app.project.as_mut().and_then(|p| p.tracks.get_mut(t)?.regions.get_mut(r)) {
        for k in keys {
            rg.ext.locked.retain(|x| *x != k);
            if on {
                rg.ext.locked.push(k);
            }
        }
    }
    app.after_edit();
}

/// Piano Roll ▸ Functions ▸ Lock / Unlock SMPTE Position on the selected notes.
pub fn command(app: &mut App, name: &str) -> bool {
    if !COMMANDS.contains(&name) || crate::evlist::focused(app) || !crate::midifunc::roll_ctx(app) || app.selected_notes.is_empty() {
        return false;
    }
    let Some((t, r)) = app.selected_region else { return false };
    let Some(rg) = app.project.as_ref().and_then(|p| p.tracks.get(t)?.regions.get(r)) else { return false };
    let keys: Vec<_> = app.selected_notes.iter().filter_map(|&i| note_key(rg, i)).collect();
    set_keys(app, t, r, keys, name == "Lock SMPTE Position");
    true
}

/// Whether note `i` of the region is locked (the Piano Roll's lock badge, help tags).
pub fn note_locked(rg: &lg_core::Region, i: usize) -> bool {
    rg.props.locked || note_key(rg, i).is_some_and(|k| rg.ext.locked.contains(&k))
}

/// Step Editor ▸ Functions ▸ Lock / Unlock SMPTE Position on the selected steps.
pub fn steps(app: &mut App, ctx: &egui::Context, on: bool) -> bool {
    let st = crate::stepedit::state(ctx);
    let Some((t, r, rg)) = crate::stepedit::region(app) else { return false };
    let lanes = st.sets.get(st.set).map(|s| s.1.clone()).unwrap_or_default();
    let g = if st.grid == 0 { 240 } else { st.grid };
    let keys: Vec<_> = st
        .sel_steps
        .iter()
        .filter_map(|&(l, pos)| {
            let (ev, _) = crate::stepedit::hit(lanes.get(l)?, &rg, pos, g)?;
            match ev {
                crate::stepedit::Ev::Note(i) => note_key(&rg, i),
                crate::stepedit::Ev::Ctl(i) => rg.ext.events.get(i).map(|e| (e.pos, e.kind & 0xF0, e.number)),
            }
        })
        .collect();
    if keys.is_empty() {
        return false;
    }
    set_keys(app, t, r, keys, on);
    true
}

/// The Step Editor's Functions menu.
pub fn step_menu(app: &mut App, ui: &mut egui::Ui) {
    ui.menu_button_fit("Functions", |ui| {
        let any = !crate::stepedit::state(ui.ctx()).sel_steps.is_empty();
        for (n, on) in [("Lock SMPTE Position", true), ("Unlock SMPTE Position", false)] {
            if ui.add_enabled(any, egui::Button::new(n)).clicked() {
                steps(app, ui.ctx(), on);
                ui.close();
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn piano_roll_lock_survives_a_tempo_change() {
        let ctx = egui::Context::default();
        let mut a = App::new(&eframe::CreationContext::_new_kittest(ctx.clone()), None);
        a.set_project(crate::demo::song(), true);
        let t = a.project.as_ref().unwrap().tracks.iter().position(|t| t.kind == lg_core::TrackKind::Instrument).unwrap();
        let note = |pos, pitch| lg_core::events::Note { channel: 0, pitch, velocity: 90, pos, len: 100, muted: false };
        let rg = lg_core::Region { name: "r".into(), start: 3840, length: 7680, notes: vec![note(3840, 60), note(5760, 62)], audio: None, muted: false, source: None, origin: None, props: Default::default(), ext: Default::default() };
        let r = { let tr = &mut a.project.as_mut().unwrap().tracks[t]; tr.regions.push(rg); tr.regions.len() - 1 };
        a.bottom = crate::app::Bottom::PianoRoll;
        a.midi.menu_roll = true;
        a.selected_region = Some((t, r));
        a.selected_notes = vec![1];
        frame(&mut a, &ctx);
        assert!(command(&mut a, "Lock SMPTE Position"));
        frame(&mut a, &ctx);
        let before = a.project.as_ref().unwrap().tracks[t].regions[r].notes.clone();
        let secs = Map::of(a.project.as_ref().unwrap()).secs_at(before[1].pos as f64);
        a.checkpoint("Tempo");
        if let Some(p) = a.project.as_mut() {
            p.tempo_map = vec![(0, p.tempo * 2.0)];
            p.tempo *= 2.0;
        }
        frame(&mut a, &ctx);
        let p = a.project.as_ref().unwrap();
        let now = &p.tracks[t].regions[r].notes;
        assert_eq!(now[0].pos, before[0].pos, "unlocked note stays on its bar");
        assert!((Map::of(p).secs_at(now[1].pos as f64) - secs).abs() < 0.002, "locked note keeps its time");
        assert!(note_locked(&p.tracks[t].regions[r], 1));
        // undo: both the tempo and the note come back
        a.undo();
        frame(&mut a, &ctx);
        assert_eq!(a.project.as_ref().unwrap().tracks[t].regions[r].notes, before);
        assert!(command(&mut a, "Unlock SMPTE Position"));
        assert!(!note_locked(&a.project.as_ref().unwrap().tracks[t].regions[r], 1));
    }
}
