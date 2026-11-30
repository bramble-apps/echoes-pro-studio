//! Track stacks as signal routing. The engine and the channel strips know nothing of stacks:
//! a Summing Stack's main track is, for them, an aux strip on a bus of its own, and its subtracks
//! are tracks whose output is that bus.
//!
//! - Joining a summing stack sets a track's output to the stack's bus; leaving it sets it back
//!   to Stereo Out (`refresh`). The output stays derived (`route`): an output the user chose
//!   in the Mixer (`mix.outputs`) is outside the stack, and takes the track out of the main
//!   track's control (mute, solo, level, sends, plug-ins).
//! - The main track's plug-ins, sends, fader, pan, mute and volume automation run on the aux
//!   (`to_engine`); MIDI regions on the main track play through all instrument subtracks.
//! - Flatten Stack keeps the subgroup as a real aux when it has processing, else routes the
//!   subtracks to the main track's output (`flattened`); a folder stack whose main track is not
//!   neutral leaves its level as a VCA.

use std::collections::HashMap;

use lg_core::arrange::{self, StackKind};
use lg_core::{Track, TrackKind};

use crate::app::{App, SendSlot};
use crate::audio::{AuxBus, Engine, Out};

/// The Logic commands this file implements the sound of.
pub const COMMANDS: &[&str] = &["Create Summing Stack", "Create Track Stack…", "Flatten Stack", "Convert Folder Stack to Summing Stack"];

/// Stack busses sit above the 256 the Mixer offers (bus = this + the main track's id).
pub const BASE: usize = 512;

fn is_summing(t: &Track) -> bool {
    t.extra.stack.is_some_and(|s| s.kind == StackKind::Summing)
}

/// The bus a summing stack's subtracks play into.
pub fn bus_of(main: &Track) -> usize {
    BASE + main.extra.id as usize
}

/// The summing stack track `i` sits in (the nearest one above it).
pub fn summing_parent(tracks: &[Track], i: usize) -> Option<usize> {
    arrange::ancestors(tracks, i).into_iter().find(|&a| is_summing(&tracks[a]))
}

/// Where track `i`'s output goes: its stack's bus unless the user routed it elsewhere in the
/// Mixer (an output of the stack's bus left over from another stack counts as Stereo Out).
pub fn route(app: &App, i: usize) -> Out {
    let explicit = app.mix.outputs.get(&i).copied();
    let Some(p) = app.project.as_ref() else { return explicit.unwrap_or_default() };
    let parent = summing_parent(&p.tracks, i);
    match (parent, explicit) {
        (Some(m), None) => Out::Bus(bus_of(&p.tracks[m])),
        (Some(m), Some(Out::Bus(b))) if b == bus_of(&p.tracks[m]) => Out::Bus(b),
        (_, Some(Out::Bus(b))) if b >= BASE => Out::Stereo,
        (_, e) => e.unwrap_or_default(),
    }
}

/// The summing stacks whose control track `i` is under: its stack if it plays into the stack's
/// bus, then that stack's own stack if the aux plays into that, and so on.
pub fn controlled_by(app: &App, i: usize) -> Vec<usize> {
    let Some(p) = app.project.as_ref() else { return Vec::new() };
    let mut out = Vec::new();
    let mut cur = i;
    while let Some(m) = summing_parent(&p.tracks, cur) {
        if route(app, cur) != Out::Bus(bus_of(&p.tracks[m])) || out.contains(&m) {
            break;
        }
        out.push(m);
        cur = m;
    }
    out
}

/// Joining and leaving: a track that came into a summing stack loses an output set before (it
/// plays into the stack's bus now); one that left it plays to Stereo Out again. Runs with the
/// track list's sync.
pub fn refresh(app: &mut App) {
    let Some(p) = app.project.as_ref() else { return };
    let mut now: HashMap<u64, u64> = HashMap::new();
    if p.tracks.iter().any(is_summing) {
        for i in 0..p.tracks.len() {
            if let Some(m) = summing_parent(&p.tracks, i) {
                now.insert(p.tracks[i].extra.id, p.tracks[m].extra.id);
            }
        }
    }
    if now == app.ta.stack_parent {
        return;
    }
    let index: HashMap<u64, usize> = p.tracks.iter().enumerate().map(|(i, t)| (t.extra.id, i)).collect();
    let before = std::mem::replace(&mut app.ta.stack_parent, now.clone());
    let mut drop_out: Vec<usize> = Vec::new();
    for (tid, parent) in &now {
        if before.get(tid) != Some(parent) {
            if let Some(&i) = index.get(tid) {
                drop_out.push(i);
            }
        }
    }
    for (tid, parent) in &before {
        if now.get(tid) != Some(parent) {
            if let Some(&i) = index.get(tid) {
                // (left: an output on the old stack's bus goes; `route` ignores it anyway)
                if matches!(app.mix.outputs.get(&i), Some(Out::Bus(b)) if *b >= BASE) {
                    drop_out.push(i);
                }
            }
        }
    }
    for i in drop_out {
        app.mix.outputs.remove(&i);
    }
}

/// The instrument subtracks under a stack main track, nested stacks included.
fn instrument_subtracks(tracks: &[Track], m: usize) -> Vec<usize> {
    arrange::members(tracks, m).filter(|&c| tracks[c].kind == TrackKind::Instrument && tracks[c].extra.stack.is_none() && tracks[c].extra.set.external.is_none()).collect()
}

/// The stacks' routing into the engine (after the tracks and the Mixer's auxes are in it):
/// subtracks to the stack's bus, the main track as an aux on that bus with its plug-ins, sends,
/// fader, pan, mute and volume automation, its MIDI regions fanned out to the instrument subtracks.
pub fn to_engine(app: &App, e: &mut Engine) {
    let Some(p) = app.project.as_ref() else { return };
    if !p.tracks.iter().any(is_summing) {
        return;
    }
    let n = p.tracks.len().min(e.tracks.len());
    e.track_out.resize(e.tracks.len(), Out::Stereo);
    e.track_bypass.resize(e.tracks.len(), Vec::new());
    for i in 0..n {
        if summing_parent(&p.tracks, i).is_some() || is_summing(&p.tracks[i]) || e.track_out[i] != Out::Stereo {
            e.track_out[i] = route(app, i);
        }
    }
    for m in (0..n).filter(|&m| is_summing(&p.tracks[m])) {
        let notes = std::mem::take(&mut e.tracks[m].notes);
        if !notes.is_empty() {
            for c in instrument_subtracks(&p.tracks, m).into_iter().filter(|&c| c < n) {
                e.tracks[c].notes.extend(notes.iter().copied());
                e.tracks[c].notes.sort_by_key(|x| x.0);
            }
        }
        let out = route(app, m);
        let bypass = std::mem::take(&mut e.track_bypass[m]);
        let pt = &mut e.tracks[m];
        let aux = AuxBus { bus: bus_of(&p.tracks[m]), volume: pt.volume, pan: pt.pan, mute: pt.mute, inserts: std::mem::take(&mut pt.inserts), bypass, output: out, sends: std::mem::take(&mut pt.sends), auto_volume: std::mem::take(&mut pt.auto_volume) };
        pt.eq = None;
        pt.instrument = None;
        pt.audio.clear();
        e.track_out[m] = Out::Off;
        e.auxes.push(aux);
    }
}

/// The Mixer moved a fader, mute or solo (`App::sync_mix`, which reset the tracks' own values):
/// the stacks' effect on the tracks again, and the stack auxes' fader, pan and mute.
pub fn mix_to_engine(app: &App, e: &mut Engine) {
    let Some(p) = app.project.as_ref() else { return };
    if !p.tracks.iter().any(|t| t.extra.stack.is_some()) {
        return;
    }
    crate::trackarea::stack_mix_with(app, &mut e.tracks, false);
    let n = p.tracks.len().min(e.tracks.len());
    let mut k = app.auxes.len();
    for m in (0..n).filter(|&m| is_summing(&p.tracks[m])) {
        if let Some(a) = e.auxes.get_mut(k) {
            if a.bus == bus_of(&p.tracks[m]) {
                a.volume = e.tracks[m].volume;
                a.pan = e.tracks[m].pan;
                a.mute = e.tracks[m].mute;
            }
        }
        k += 1;
    }
}

/// Folds the main track's level into a track's engine volume: the fader, and the main track's
/// volume automation as a VCA does (`main`: its curve, absolute gains).
pub fn scale_by_folder(volume: &mut f32, curve: &mut Vec<(u32, f32)>, main_gain: f32, main_curve: &[(u32, f32)]) {
    let base = *volume;
    if !main_curve.is_empty() {
        let mut ticks: Vec<u32> = curve.iter().map(|c| c.0).chain(main_curve.iter().map(|c| c.0)).collect();
        ticks.sort_unstable();
        ticks.dedup();
        let own = curve.clone();
        *curve = ticks
            .into_iter()
            .map(|t| {
                let a = crate::automation::curve_at(&own, t as f64).unwrap_or(base);
                let m = crate::automation::curve_at(main_curve, t as f64).unwrap_or(main_gain);
                (t, a * m)
            })
            .collect();
    } else {
        for c in curve.iter_mut() {
            c.1 *= main_gain;
        }
    }
    *volume = base * main_gain;
}

/// What flattening a stack leaves behind: the main track and its channel strip settings as they
/// were, taken before the tracks moved.
pub struct Removed {
    pub kind: StackKind,
    pub track: Track,
    pub sends: Vec<SendSlot>,
    pub output: Option<Out>,
    /// The main track's fader automation (volume lane) is not empty.
    pub volume_automation: bool,
    pub bus: usize,
    /// The tracks that played into its bus (indexes before the flatten).
    pub controlled: Vec<usize>,
}

pub fn removed(app: &App, i: usize) -> Option<Removed> {
    let t = app.project.as_ref()?.tracks.get(i)?.clone();
    let kind = t.extra.stack?.kind;
    let volume_automation = !crate::automation::for_engine(app, i).0.is_empty() || t.automation.iter().any(|l| l.plugin.is_none() && l.param == crate::automation::VOLUME && !l.points.is_empty());
    let controlled = arrange::members(&app.project.as_ref()?.tracks, i).filter(|&c| controlled_by(app, c).first() == Some(&i)).collect();
    Some(Removed { kind, controlled, bus: bus_of(&t), track: t, sends: app.sends.get(&i).cloned().unwrap_or_default(), output: app.mix.outputs.get(&i).copied(), volume_automation })
}

/// Has the aux processing: plug-ins, sends, a moved fader or pan, volume automation?
fn has_processing(r: &Removed) -> bool {
    let fx = r.track.plugins.iter().any(|u| u.slot >= 3 && !u.name.is_empty() && u.name != "Channel EQ");
    fx || !r.sends.is_empty() || r.track.volume_db != 0.0 || r.track.pan != 0.0 || r.volume_automation
}

/// After the stack's main track went (`subs`: its former subtracks, now at their new indexes):
/// a folder stack with a moved fader or automation leaves a VCA with the main track's level;
/// a summing stack with processing leaves its aux as a Mixer aux (subtracks on its bus), else
/// the subtracks go to the main track's output and the aux is gone.
pub fn flattened(app: &mut App, r: Removed, subs: std::ops::Range<usize>) {
    match r.kind {
        StackKind::Folder => {
            if r.track.volume_db != 0.0 || r.track.mute || r.volume_automation {
                let members: Vec<usize> = subs.collect();
                let v = crate::mixstate::new_vca(app, &members);
                if let Some(x) = app.mix.vcas.get_mut(v) {
                    x.name = r.track.name.clone();
                    x.volume_db = r.track.volume_db;
                    x.mute = r.track.mute;
                    x.solo = r.track.solo;
                }
                app.sync_mix();
            }
        }
        StackKind::Summing => {
            // (the tracks the stack controlled, at their new places; the ones the user routed
            // elsewhere keep their output)
            let on_bus: Vec<usize> = r.controlled.iter().map(|c| c - 1).collect();
            if has_processing(&r) {
                let k = crate::mixstate::new_aux(app, None);
                let bus = app.auxes[k].bus;
                let a = &mut app.auxes[k];
                a.name = r.track.name.clone();
                a.volume_db = r.track.volume_db;
                a.pan = r.track.pan;
                a.mute = r.track.mute;
                a.inserts = r.track.plugins.iter().filter(|u| u.slot >= 3 && !u.name.is_empty() && u.name != "Channel EQ").cloned().collect();
                a.output = r.output.filter(|o| !matches!(o, Out::Bus(b) if *b >= BASE)).unwrap_or_default();
                if !r.sends.is_empty() {
                    app.sends.insert(crate::mixer::AUX + k, r.sends.clone());
                }
                for i in on_bus {
                    app.mix.outputs.insert(i, Out::Bus(bus));
                }
            } else {
                let out = r.output.filter(|o| !matches!(o, Out::Bus(b) if *b >= BASE)).unwrap_or_default();
                for i in on_bus {
                    if out == Out::Stereo {
                        app.mix.outputs.remove(&i);
                    } else {
                        app.mix.outputs.insert(i, out);
                    }
                }
            }
            app.sync_mix();
        }
        StackKind::PackedFolder => {}
    }
}

/// A subtrack `t` of a summing stack routed to a new bus: the aux made for it (an audio
/// subgroup inside the stack) gets a track, placed as the stack's bottom subtrack. Part of the
/// Output change's undo step.
pub fn subgroup_into_stack(app: &mut App, t: usize, aux: usize) -> bool {
    let Some(p) = app.project.as_ref() else { return false };
    let Some(m) = arrange::parent(&p.tracks, t).filter(|&m| is_summing(&p.tracks[m])) else { return false };
    let end = arrange::members(&p.tracks, m).end;
    let depth = p.tracks[m].extra.depth + 1;
    let keep = app.mix.selected.clone();
    app.mix.selected = [crate::mixer::AUX + aux].into_iter().collect();
    let undo = app.undo.len();
    let made = crate::mixplus::create_tracks(app, false);
    app.undo.truncate(undo);
    app.mix.selected = keep;
    if !made {
        return false;
    }
    let Some(p) = app.project.as_mut() else { return false };
    let n = p.tracks.len() - 1;
    let mut tracks = p.tracks.clone();
    let order = if end < n { arrange::move_group(&mut tracks, n, end) } else { Some((0..tracks.len()).collect()) };
    let Some(order) = order else { return false };
    let at = order.iter().position(|&k| k == n).unwrap_or(n);
    tracks[at].extra.depth = depth;
    p.tracks = tracks;
    let old = std::mem::take(&mut app.programs);
    app.programs = order.iter().map(|&k| old.get(k).copied().unwrap_or(0)).collect();
    if let Some(x) = app.mix.x.aux_track.get_mut(&(crate::mixer::AUX + aux)) {
        *x = at;
    }
    app.after_edit();
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audio::PlayTrack;

    #[test]
    fn a_subgroup_aux_made_in_a_summing_stack_is_its_bottom_subtrack() {
        let mut app = stacked();
        // main, T0, T1, T2: T0 sent to a new bus
        let n_aux = app.auxes.len();
        crate::mixstate::set_output(&mut app, 1, Out::Bus(40));
        assert_eq!(app.auxes.len(), n_aux + 1);
        let p = app.project.as_ref().unwrap();
        assert_eq!(p.tracks.len(), 5);
        assert_eq!(p.tracks[3].extra.depth, 1, "inside the stack, at its bottom");
        assert_eq!(p.tracks[4].name, "T2", "the track after the stack stays after it");
        assert_eq!(arrange::members(&p.tracks, 0).end, 4);
        assert_eq!(app.programs.len(), 5);
        // outside a stack: no track
        crate::mixstate::set_output(&mut app, 4, Out::Bus(41));
        assert_eq!(app.project.as_ref().unwrap().tracks.len(), 5);
    }

    fn play(notes: Vec<(u32, u32, u8, u8)>) -> PlayTrack {
        PlayTrack { channel: 0, program: 0, notes, audio: Vec::new(), volume: 1.0, pan: 0.0, mute: false, solo: false, eq: None, instrument: None, instrument_floats: Vec::new(), instrument_state: None, inserts: Vec::new(), sends: Vec::new(), auto_volume: Vec::new(), auto_pan: Vec::new() }
    }

    /// Three tracks (T0 T1 T2) with the first two in a summing stack "Sum": main at 0.
    fn stacked() -> App {
        let mut app = crate::tm::test_app();
        let p = app.project.as_mut().unwrap();
        p.tracks.truncate(0);
        for k in 0..3 {
            let mut t = Track::new(&format!("T{k}"), TrackKind::Instrument);
            t.extra.id = 10 + k as u64;
            p.tracks.push(t);
        }
        app.programs = vec![0; 3];
        app.after_edit();
        assert!(crate::trackarea::create_stack(&mut app, StackKind::Summing, vec![0, 1]));
        app
    }

    #[test]
    fn stack_joins_set_the_bus_and_leaves_set_stereo_out() {
        let mut app = stacked();
        let p = app.project.as_ref().unwrap();
        // main, T0, T1, T2
        assert!(is_summing(&p.tracks[0]) && p.tracks[1].extra.depth == 1);
        let bus = bus_of(&p.tracks[0]);
        assert_eq!(route(&app, 1), Out::Bus(bus));
        assert_eq!(route(&app, 2), Out::Bus(bus));
        assert_eq!(route(&app, 3), Out::Stereo, "outside the stack");
        assert_eq!(crate::mixstate::output_of(&app, 1), Out::Bus(bus), "the Mixer shows it");
        let e = app.engine.lock().unwrap();
        assert_eq!(e.track_out[1], Out::Bus(bus));
        assert_eq!(e.track_out[0], Out::Off, "the main track is the aux");
        assert!(e.auxes.iter().any(|a| a.bus == bus));
        drop(e);
        // a track added to the stack loses the output it had
        app.mix.outputs.insert(3, Out::Bus(7));
        let p = app.project.as_mut().unwrap();
        let mut t3 = p.tracks.remove(3);
        t3.extra.depth = 1;
        p.tracks.insert(3, t3);
        app.after_edit();
        assert_eq!(route(&app, 3), Out::Bus(bus));
        assert!(!app.mix.outputs.contains_key(&3));
        // flattened out: Stereo Out again
        let p = app.project.as_mut().unwrap();
        p.tracks[3].extra.depth = 0;
        app.after_edit();
        assert_eq!(route(&app, 3), Out::Stereo);
    }

    #[test]
    fn outputs_follow_their_tracks_when_the_list_changes() {
        let mut app = stacked();
        app.mix.outputs.insert(3, Out::Bus(7));
        // a new stack above shifts the indexes
        assert!(crate::trackarea::create_stack(&mut app, StackKind::Folder, vec![3]));
        let at = app.project.as_ref().unwrap().tracks.iter().position(|t| t.name == "T2").unwrap();
        assert_eq!(app.mix.outputs.get(&at), Some(&Out::Bus(7)));
    }

    #[test]
    fn the_main_tracks_aux_runs_its_plugins_sends_and_fader_on_the_sum() {
        let mut app = stacked();
        {
            let p = app.project.as_mut().unwrap();
            p.tracks[0].volume_db = -6.0;
            p.tracks[0].plugins.push(lg_core::plugin::Plugin { name: "Compressor".into(), preset: String::new(), params: vec![0.5], channel: 0, slot: 3, bypass: false, format: 0, state: None });
        }
        app.sends.insert(0, vec![SendSlot { bus: 3, level_db: -3.0, pre: false }]);
        app.load_engine();
        let e = app.engine.lock().unwrap();
        let bus = bus_of(&app.project.as_ref().unwrap().tracks[0]);
        let aux = e.auxes.iter().find(|a| a.bus == bus).expect("the stack's aux");
        assert_eq!(aux.inserts.len(), 1, "its plug-ins run on the sum");
        assert_eq!(aux.inserts[0].0, "Compressor");
        assert!((aux.volume - crate::app::db_to_gain(-6.0)).abs() < 1e-4, "its fader is the sum's fader");
        assert_eq!(aux.sends.len(), 1, "its sends send the sum");
        assert_eq!(aux.output, Out::Stereo);
        assert!(e.tracks[0].inserts.is_empty() && e.tracks[0].sends.is_empty());
        // the subtracks keep their own volume (no double fader)
        assert!((e.tracks[1].volume - 1.0).abs() < 1e-4);
    }

    #[test]
    fn mute_and_solo_of_the_main_track_reach_the_subtracks_that_play_into_it() {
        let mut app = stacked();
        app.project.as_mut().unwrap().tracks[0].mute = true;
        app.project.as_mut().unwrap().tracks[0].solo = true;
        app.load_engine();
        {
            let e = app.engine.lock().unwrap();
            assert!(e.tracks[1].mute && e.tracks[1].solo && e.tracks[2].mute);
            assert!(!e.tracks[3].mute && !e.tracks[3].solo);
            let bus = bus_of(&app.project.as_ref().unwrap().tracks[0]);
            assert!(e.auxes.iter().find(|a| a.bus == bus).unwrap().mute);
        }
        // T0 routed outside the stack: out of the main track's control
        app.mix.outputs.insert(1, Out::Stereo);
        assert_eq!(controlled_by(&app, 1), Vec::<usize>::new());
        assert_eq!(controlled_by(&app, 2), vec![0]);
        app.load_engine();
        let e = app.engine.lock().unwrap();
        assert!(!e.tracks[1].mute && !e.tracks[1].solo, "no longer controlled");
        assert!(e.tracks[2].mute);
        assert_eq!(e.track_out[1], Out::Stereo);
    }

    #[test]
    fn midi_on_the_main_track_plays_through_every_instrument_subtrack() {
        let mut app = stacked();
        // a region on the main track
        let r = lg_core::Region { name: "r".into(), start: 0, length: 3840, notes: vec![lg_core::events::Note { channel: 0, pitch: 64, velocity: 90, pos: 0, len: 100, muted: false }], audio: None, muted: false, source: None, origin: None, props: Default::default(), ext: Default::default() };
        app.project.as_mut().unwrap().tracks[0].regions.push(r);
        app.load_engine();
        let e = app.engine.lock().unwrap();
        assert!(e.tracks[0].notes.is_empty(), "the main track plays nothing itself");
        assert!(e.tracks[1].notes.iter().any(|n| n.2 == 64) && e.tracks[2].notes.iter().any(|n| n.2 == 64));
        assert!(!e.tracks[3].notes.iter().any(|n| n.2 == 64), "not outside the stack");
    }

    #[test]
    fn engine_routes_the_sum_through_the_aux_to_the_stereo_out() {
        // two tracks into the bus, the aux's fader down: the sum is heard at the aux's level
        let mut e = Engine::new();
        e.compensate = false;
        let click = |v: f32| PlayTrack { audio: vec![(0, std::sync::Arc::new(vec![v; 2 * 64]))], ..play(Vec::new()) };
        e.tracks = vec![click(0.0), click(0.2), click(0.2)];
        e.track_out = vec![Out::Off, Out::Bus(512), Out::Bus(512)];
        e.auxes = vec![AuxBus { bus: 512, volume: 0.5, pan: 0.0, mute: false, inserts: Vec::new(), bypass: Vec::new(), output: Out::Stereo, sends: Vec::new(), auto_volume: Vec::new() }];
        let mut out = vec![0.0f32; 2 * 16];
        e.playing = true;
        e.render(&mut out);
        let peak = out.iter().fold(0f32, |a, b| a.max(b.abs()));
        assert!(peak > 0.0 && peak < 0.3, "{peak}");
        // muted aux: silence
        e.auxes[0].mute = true;
        e.locate(0.0);
        let mut out = vec![0.0f32; 2 * 16];
        e.render(&mut out);
        assert!(out.iter().all(|x| x.abs() < 1e-6));
    }

    #[test]
    fn aux_volume_automation_follows_the_main_tracks_lane() {
        let mut app = stacked();
        {
            let p = app.project.as_mut().unwrap();
            p.tracks[0].automation.push(lg_core::project::AutoLane { param: crate::automation::VOLUME, points: vec![(0, 100), (960, 50)], ..Default::default() });
        }
        app.load_engine();
        let e = app.engine.lock().unwrap();
        let bus = bus_of(&app.project.as_ref().unwrap().tracks[0]);
        let aux = e.auxes.iter().find(|a| a.bus == bus).unwrap();
        assert!(!aux.auto_volume.is_empty(), "the lane moves the aux's fader");
        assert!(e.tracks[1].auto_volume.is_empty(), "and not the subtracks'");
    }

    #[test]
    fn folder_vca_automation_becomes_the_aux_volume_automation_on_conversion() {
        let mut app = crate::tm::test_app();
        let p = app.project.as_mut().unwrap();
        p.tracks.truncate(0);
        for k in 0..2 {
            let mut t = Track::new(&format!("T{k}"), TrackKind::Instrument);
            t.extra.id = 10 + k as u64;
            p.tracks.push(t);
        }
        app.programs = vec![0; 2];
        app.after_edit();
        assert!(crate::trackarea::create_stack(&mut app, StackKind::Folder, vec![0, 1]));
        app.project.as_mut().unwrap().tracks[0].automation.push(lg_core::project::AutoLane { param: crate::automation::VOLUME, points: vec![(0, 100), (960, 50)], ..Default::default() });
        app.load_engine();
        {
            // as a folder: the lane scales the subtracks like a VCA
            let e = app.engine.lock().unwrap();
            assert!(!e.tracks[1].auto_volume.is_empty() && e.auxes.is_empty());
        }
        app.selected_track = Some(0);
        assert!(crate::trackarea::command(&mut app, "Convert Folder Stack to Summing Stack"));
        let e = app.engine.lock().unwrap();
        let bus = bus_of(&app.project.as_ref().unwrap().tracks[0]);
        let aux = e.auxes.iter().find(|a| a.bus == bus).expect("the summing aux");
        assert!(!aux.auto_volume.is_empty(), "the lane is the aux's volume automation");
        assert!(e.tracks[1].auto_volume.is_empty(), "the subtracks aren't scaled twice");
    }

    #[test]
    fn flatten_summing_keeps_a_subgroup_with_processing() {
        let mut app = stacked();
        app.project.as_mut().unwrap().tracks[0].plugins.push(lg_core::plugin::Plugin { name: "Compressor".into(), preset: String::new(), params: vec![0.5], channel: 0, slot: 3, bypass: false, format: 0, state: None });
        let auxes = app.auxes.len();
        app.selected_track = Some(0);
        assert!(crate::trackarea::command(&mut app, "Flatten Stack"));
        assert_eq!(app.auxes.len(), auxes + 1, "the subgroup stays");
        let a = app.auxes.last().unwrap().clone();
        assert_eq!(a.inserts.len(), 1);
        assert_eq!(app.mix.outputs.get(&0), Some(&Out::Bus(a.bus)));
        assert_eq!(app.mix.outputs.get(&1), Some(&Out::Bus(a.bus)));
        assert_eq!(route(&app, 2), Out::Stereo);
    }

    #[test]
    fn flatten_summing_without_processing_routes_to_the_main_output_and_drops_the_aux() {
        let mut app = stacked();
        let auxes = app.auxes.len();
        // the aux's own output: Bus 4
        app.mix.outputs.insert(0, Out::Bus(4));
        app.selected_track = Some(0);
        assert!(crate::trackarea::command(&mut app, "Flatten Stack"));
        assert_eq!(app.auxes.len(), auxes, "no aux left");
        assert_eq!(app.mix.outputs.get(&0), Some(&Out::Bus(4)), "the subtracks go where the aux went");
        assert_eq!(app.mix.outputs.get(&1), Some(&Out::Bus(4)));
        // and on Stereo Out: nothing set
        let mut app = stacked();
        app.selected_track = Some(0);
        assert!(crate::trackarea::command(&mut app, "Flatten Stack"));
        assert_eq!(route(&app, 0), Out::Stereo);
        assert!(app.mix.outputs.is_empty());
    }

    #[test]
    fn flatten_folder_drops_a_neutral_main_track_and_keeps_the_level_otherwise() {
        let mk = |db: f32| {
            let mut app = crate::tm::test_app();
            let p = app.project.as_mut().unwrap();
            p.tracks.truncate(0);
            for k in 0..2 {
                let mut t = Track::new(&format!("T{k}"), TrackKind::Instrument);
                t.extra.id = 10 + k as u64;
                p.tracks.push(t);
            }
            app.programs = vec![0; 2];
            app.after_edit();
            assert!(crate::trackarea::create_stack(&mut app, StackKind::Folder, vec![0, 1]));
            app.project.as_mut().unwrap().tracks[0].volume_db = db;
            app.selected_track = Some(0);
            assert!(crate::trackarea::command(&mut app, "Flatten Stack"));
            app
        };
        let app = mk(0.0);
        assert_eq!(app.project.as_ref().unwrap().tracks.len(), 2, "the main track is deleted");
        assert!(app.mix.vcas.is_empty());
        let app = mk(-4.0);
        assert_eq!(app.project.as_ref().unwrap().tracks.len(), 2);
        assert_eq!(app.mix.vcas.len(), 1, "the level stays as a VCA");
        assert_eq!(app.mix.vcas[0].volume_db, -4.0);
        assert_eq!(app.mix.vca_of.get(&0), Some(&0));
    }
}
