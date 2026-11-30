//! Environment extras of the score-10 round (model in lg_core::envscore): Reassign Track's
//! Environment objects, the tempo fader while the song runs, the preview strip's gain and the
//! fader Control pop-up.

#[allow(unused_imports)]
use crate::menuscroll::{PopupFit as _, ResponseFit as _, UiFit as _};
use std::collections::BTreeMap;

use lg_core::envscore as es;

use crate::app::App;

#[derive(Default)]
pub struct State {
    pub tempo: es::TempoFader,
    /// A track reassigned to a multi-instrument subchannel: its channel (1-16).
    pub track_sub: BTreeMap<usize, u8>,
    last_sel: Option<usize>,
    /// MIDI regions played through the Environment: each routed track's notes (start, end, pitch,
    /// velocity), where the playhead was, and the notes sounding (track, pitch, end).
    pub region_notes: std::sync::Mutex<Vec<(usize, Vec<(u32, u32, u8, u8)>)>>,
    pub region_pos: f64,
    pub region_on: Vec<(usize, u8, u32)>,
    /// The MIDI Click object and the Metronome settings as last seen (metroset.rs mirrors them).
    pub click_snap: Option<(Vec<String>, Vec<String>)>,
    /// What the strip objects were last synced to (tracks, aux strips, output strips).
    pub strip_sig: Option<(usize, usize, Vec<u16>)>,
    /// The MIDI regions each track (by id) has had, by start: a new one takes the Staff Style (envinst.rs).
    pub seen_regions: BTreeMap<u64, std::collections::BTreeSet<u32>>,
    /// The GM mixer's knob label pop-up: (object, knob 1-3, where).
    pub knob_pop: Option<(lg_core::environment::Id, u8, egui::Pos2)>,
}

/// The tempo meta event (fader Output Meta 100) arrived with value `val`. While the song plays or
/// records the Tempo List is off until it stops (and recording keeps the moves); stopped, the
/// tempo is simply set.
pub fn tempo_meta(app: &mut App, val: u8) {
    let bpm = es::tempo_bpm(val as i32);
    let (running, rec) = (app.playing() || app.recording(), app.recording());
    let pos = app.position().max(0.0) as u32;
    if app.hub.envx.tempo.moved(running, rec, pos, bpm) {
        if let Ok(mut e) = app.engine.lock() {
            e.tempo = bpm;
            e.tempo_map = vec![(0, bpm)];
        }
    } else {
        app.set_tempo(bpm);
    }
}

/// Each frame: the song stopped, so the recorded tempo changes go into the Tempo List and it is on again.
pub fn frame(app: &mut App) {
    let t = &app.hub.envx.tempo;
    if (t.override_bpm.is_none() && t.rec.is_empty()) || app.playing() || app.recording() {
        return;
    }
    let mut tf = std::mem::take(&mut app.hub.envx.tempo);
    let Some(p) = app.project.as_mut() else { return };
    let had_rec = !tf.rec.is_empty();
    tf.stopped(&mut p.tempo_map);
    if p.tempo_map.is_empty() {
        p.tempo_map.push((0, p.tempo));
    }
    p.tempo = p.tempo_map[0].1;
    let (tempo, map) = (p.tempo, p.tempo_map.clone());
    if had_rec {
        app.dirty = true;
    }
    if let Ok(mut e) = app.engine.lock() {
        e.tempo = tempo;
        e.tempo_map = map;
    }
}

/// A track's route to an Environment object is cleared (Reassign Track to a channel strip, Not
/// Assigned or Folder).
pub fn clear_route(app: &mut App, t: usize) {
    app.hub.env.track_obj.remove(&t);
    app.hub.envx.track_sub.remove(&t);
}

/// Reassign Track's Environment entries: every object type with Assignable on, one pop-up per type
/// (a multi-instrument by its assignable subchannels). Returns true when one was chosen.
pub fn reassign_menu(app: &mut App, ui: &mut egui::Ui, t: usize) -> bool {
    let targets = es::assignable_targets(&app.hub.env.env);
    let cur = (app.hub.env.track_obj.get(&t).copied(), app.hub.envx.track_sub.get(&t).copied());
    let mut kinds: Vec<lg_core::environment::Kind> = targets.iter().map(|x| x.kind).collect();
    kinds.dedup();
    let mut pick = None;
    ui.menu_button_fit("Environment", |ui| {
        if kinds.is_empty() {
            ui.label("No assignable objects");
        }
        for k in &kinds {
            ui.menu_button_fit(k.name(), |ui| {
                for x in targets.iter().filter(|x| x.kind == *k) {
                    if ui.add(egui::Button::selectable(cur == (Some(x.id), x.sub), &x.name)).clicked() {
                        pick = Some((x.id, x.sub));
                        ui.close();
                    }
                }
            });
        }
    });
    let Some((id, sub)) = pick else { return false };
    app.hub.env.track_obj.insert(t, id);
    match sub {
        Some(n) => app.hub.envx.track_sub.insert(t, n),
        None => app.hub.envx.track_sub.remove(&t),
    };
    let n = app.hub.env.env.obj(id).map(|o| o.name.clone()).unwrap_or_default();
    app.tell(format!("Track {} plays through “{n}”", t + 1));
    crate::envinst::route_changed(app, t);
    true
}

/// The gain audio auditioned in the browsers plays at: the preview channel strip's fader.
pub fn preview_gain(app: &App) -> f32 {
    crate::envstrip::preview_mix(app).gain
}

/// The fader's Control -1- as a pop-up of controller names.
pub fn control_popup(ui: &mut egui::Ui, id: impl std::hash::Hash + std::fmt::Debug, v: &mut i32) {
    egui::ComboBox::from_id_salt(id).selected_text(es::control_name(*v)).width(150.0).show_ui(ui, |ui| {
        for n in 0..128 {
            ui.selectable_value(v, n, es::control_name(n));
        }
    });
}

/// Option-selecting a track whose output is an instrument object resends its Program, Volume and
/// Pan values (the ones ticked in the Object inspector).
pub fn select_frame(app: &mut App, ctx: &egui::Context) {
    use lg_core::environment::Kind;
    knob_popup(app, ctx);
    let sel = app.selected_track;
    if sel == app.hub.envx.last_sel {
        return;
    }
    app.hub.envx.last_sel = sel;
    if !ctx.input(|i| i.modifiers.alt) {
        return;
    }
    let Some(t) = sel else { return };
    let Some(&id) = app.hub.env.track_obj.get(&t) else { return };
    let Some(o) = app.hub.env.env.obj(id).cloned() else { return };
    if !matches!(o.kind, Kind::Instrument | Kind::MultiInstrument | Kind::MappedInstrument) || o.port.is_empty() {
        return;
    }
    let pre = app.hub.envx.track_sub.get(&t).map(|n| format!("s{n}")).unwrap_or_default();
    for m in lg_core::environment::instrument_setup_sysex(&o, &pre) {
        app.hub.outs.send(&o.port, &m);
    }
    for ev in lg_core::environment::instrument_setup(&o, &pre) {
        if let Some(b) = ev.bytes() {
            app.hub.outs.send(&o.port, &b);
        }
    }
    app.tell("Program, Volume and Pan resent");
}

/// The pop-up of controller names that a click on a GM mixer knob's label opens.
fn knob_popup(app: &mut App, ctx: &egui::Context) {
    let Some((id, k, pos)) = app.hub.envx.knob_pop else { return };
    let key = format!("k{k}");
    let cur = app.hub.env.env.obj(id).map_or(0, |o| o.p(&key));
    let mut pick = None;
    let area = egui::Area::new(egui::Id::new("env-knob-pop")).order(egui::Order::Foreground).fixed_pos(pos).show(ctx, |ui| {
        egui::Frame::popup(ui.style()).show(ui, |ui| {
            egui::ScrollArea::vertical().max_height(280.0).show(ui, |ui| {
                for n in 0..128 {
                    if ui.selectable_label(n == cur, es::control_name(n)).clicked() {
                        pick = Some(n);
                    }
                }
            });
        });
    });
    let outside = ctx.input(|i| i.pointer.any_pressed() && i.pointer.interact_pos().is_some_and(|q| !area.response.rect.contains(q))) || ctx.input(|i| i.key_pressed(egui::Key::Escape));
    if let Some(n) = pick {
        crate::envwin::checkpoint(app);
        if let Some(o) = app.hub.env.env.obj_mut(id) {
            o.set(&key, n);
        }
    }
    if pick.is_some() || outside {
        app.hub.envx.knob_pop = None;
    }
}
