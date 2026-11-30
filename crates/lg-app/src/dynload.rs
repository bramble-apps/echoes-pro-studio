//! Project Settings ▸ General ▸ Only load plug-ins needed for project playback, as Logic's: when a
//! project opens with it on, only the channel strips that take part in playback get their
//! plug-ins built (instrument and Audio FX): the focused track, tracks with regions that are not
//! frozen, audio tracks with Record Enable or Input Monitoring on, strips with a plug-in that makes
//! sound on its own, and the aux strips fed by any of those. The others stay inactive: their
//! plug-ins are not instantiated in the engine (no memory, no CPU) and the Mixer shows their
//! slots dimmed. An inactive strip loads its plug-ins when it is selected, gets a region, is
//! unfrozen, gets a plug-in, is record enabled or monitored, gets a new input, when one of its
//! plug-ins, its EQ display or its gain reduction meter is clicked, from an empty slot's
//! Activate Plug-ins item, or before Selection-Based Processing. Tracks turned off never load
//! theirs.
//!
//! Kept apart from the Tracks area: the state is per channel strip (track id or aux number).

use crate::app::App;
use std::cell::RefCell;
use std::collections::HashMap;

pub const KEY: &str = "General /  / Only load plug-ins needed for project playback";

/// Plug-ins that make sound without input (a strip holding one is always needed).
const SELF_GENERATING: &[&str] = &["Test Oscillator", "Ultrabeat"];

/// What may make an inactive track load its plug-ins when it changes.
#[derive(Clone, Debug, PartialEq, Default)]
struct Sig {
    selected: bool,
    regions: usize,
    frozen: bool,
    plugins: usize,
    armed: bool,
    monitored: bool,
    input: String,
}

#[derive(Default)]
pub struct State {
    /// Inactive tracks (by id) and what they looked like when they went inactive.
    tracks: HashMap<u64, Sig>,
    /// Inactive aux strips (by aux number) and their plug-in count then.
    auxes: HashMap<usize, usize>,
}

thread_local! {
    static ST: RefCell<State> = RefCell::new(State::default());
}

fn on(app: &App) -> bool {
    app.proj.on(KEY)
}

fn sig(app: &App, i: usize) -> Sig {
    let Some(t) = app.project.as_ref().and_then(|p| p.tracks.get(i)) else { return Sig::default() };
    Sig {
        selected: app.selected_track == Some(i),
        regions: t.regions.len(),
        frozen: t.extra.set.frozen,
        plugins: t.plugins.iter().filter(|u| !u.name.is_empty()).count(),
        armed: app.armed.contains(&i),
        monitored: app.monitoring.contains(&i),
        input: format!("{:?}{:?}", app.mix.inputs.get(&i), t.extra.set.midi.input),
    }
}

fn self_generating<'a>(mut names: impl Iterator<Item = &'a str>) -> bool {
    names.any(|n| SELF_GENERATING.iter().any(|s| n.contains(s)))
}

/// Which tracks and auxes playback needs (Logic's rules, above).
pub fn needed(app: &App) -> (Vec<bool>, Vec<bool>) {
    let Some(p) = app.project.as_ref() else { return (Vec::new(), Vec::new()) };
    let tracks: Vec<bool> = p
        .tracks
        .iter()
        .enumerate()
        .map(|(i, t)| {
            let s = sig(app, i);
            !t.extra.set.off
                && (s.selected
                    || (s.regions > 0 && !s.frozen)
                    || s.armed
                    || s.monitored
                    || self_generating(t.plugins.iter().map(|u| u.name.as_str())))
        })
        .collect();
    // the signal path: auxes fed (send or output) by a needed strip, repeated for aux chains
    let mut auxes: Vec<bool> = app.auxes.iter().map(|a| self_generating(a.inserts.iter().map(|u| u.name.as_str()))).collect();
    let feeds = |strip: usize, bus: usize| -> bool {
        app.sends.get(&strip).is_some_and(|v| v.iter().any(|s| s.bus == bus)) || app.mix.outputs.get(&strip) == Some(&crate::audio::Out::Bus(bus))
    };
    loop {
        let mut changed = false;
        for (k, a) in app.auxes.iter().enumerate() {
            if auxes[k] {
                continue;
            }
            let fed = tracks.iter().enumerate().any(|(i, n)| *n && feeds(i, a.bus))
                || (0..app.auxes.len()).any(|j| j != k && auxes[j] && (feeds(crate::mixer::AUX + j, a.bus) || app.auxes[j].output == crate::audio::Out::Bus(a.bus)));
            if fed {
                auxes[k] = true;
                changed = true;
            }
        }
        if !changed {
            break;
        }
    }
    (tracks, auxes)
}

/// A project opened: with the setting on, the strips playback doesn't need go inactive.
pub fn after_open(app: &mut App) {
    let any = ST.with(|s| {
        let mut s = s.borrow_mut();
        s.tracks.clear();
        s.auxes.clear();
        if !on(app) {
            return false;
        }
        let (t, a) = needed(app);
        let Some(p) = app.project.as_ref() else { return false };
        for (i, n) in t.iter().enumerate() {
            if !n {
                s.tracks.insert(p.tracks[i].extra.id, sig(app, i));
            }
        }
        for (k, n) in a.iter().enumerate() {
            if !n {
                s.auxes.insert(k, app.auxes[k].inserts.len());
            }
        }
        !s.tracks.is_empty() || !s.auxes.is_empty()
    });
    if any {
        app.load_engine();
    }
}

/// Is mixer strip `strip` (a track index, or AUX + k) inactive?
pub fn inactive(app: &App, strip: usize) -> bool {
    ST.with(|s| {
        let s = s.borrow();
        if strip >= crate::mixer::AUX {
            return s.auxes.contains_key(&(strip - crate::mixer::AUX));
        }
        let off = app.project.as_ref().and_then(|p| p.tracks.get(strip)).is_some_and(|t| t.extra.set.off);
        let id = app.project.as_ref().and_then(|p| p.tracks.get(strip)).map(|t| t.extra.id);
        (off && on(app)) || id.is_some_and(|id| s.tracks.contains_key(&id))
    })
}

/// Loads an inactive strip's plug-ins (a click on them, Activate Plug-ins…). Tracks turned off
/// stay unloaded. True if something was loaded.
pub fn activate(app: &mut App, strip: usize) -> bool {
    let done = ST.with(|s| {
        let mut s = s.borrow_mut();
        if strip >= crate::mixer::AUX {
            return s.auxes.remove(&(strip - crate::mixer::AUX)).is_some();
        }
        let Some(t) = app.project.as_ref().and_then(|p| p.tracks.get(strip)) else { return false };
        !t.extra.set.off && s.tracks.remove(&t.extra.id).is_some()
    });
    if done {
        app.load_engine();
    }
    done
}

/// Each frame: an inactive track that was selected, got a region, was unfrozen, got a plug-in,
/// was record enabled or monitored, or got a new input loads its plug-ins; the setting turned
/// off loads everything.
pub fn frame(app: &mut App) {
    let empty = ST.with(|s| {
        let s = s.borrow();
        s.tracks.is_empty() && s.auxes.is_empty()
    });
    if empty {
        return;
    }
    if !on(app) {
        ST.with(|s| *s.borrow_mut() = State::default());
        app.load_engine();
        return;
    }
    let Some(p) = app.project.as_ref() else { return };
    let ids: Vec<(usize, u64)> = p.tracks.iter().enumerate().map(|(i, t)| (i, t.extra.id)).collect();
    let mut wake = Vec::new();
    ST.with(|s| {
        let s = s.borrow();
        for (i, id) in &ids {
            if let Some(old) = s.tracks.get(id) {
                if &sig(app, *i) != old {
                    wake.push(*i);
                }
            }
        }
        for (k, n) in &s.auxes {
            if app.auxes.get(*k).is_some_and(|a| a.inserts.len() != *n) {
                wake.push(crate::mixer::AUX + k);
            }
        }
    });
    let mut changed = false;
    for w in wake {
        changed |= ST.with(|s| {
            let mut s = s.borrow_mut();
            if w >= crate::mixer::AUX {
                return s.auxes.remove(&(w - crate::mixer::AUX)).is_some();
            }
            let t = &app.project.as_ref().unwrap().tracks[w];
            !t.extra.set.off && s.tracks.remove(&t.extra.id).is_some()
        });
    }
    if changed {
        app.load_engine();
    }
}

/// The engine's strips: inactive ones get no instrument and no Audio FX (nothing is built).
pub fn strip_tracks(app: &App, tracks: &mut [crate::audio::PlayTrack]) {
    for (i, t) in tracks.iter_mut().enumerate() {
        if inactive(app, i) {
            t.instrument = None;
            t.instrument_floats.clear();
            t.instrument_state = None;
            t.inserts.clear();
        }
    }
}

/// The aux strips' Audio FX in the engine (inactive ones: none).
pub fn strip_auxes(app: &App, e: &mut crate::audio::Engine) {
    for (k, a) in e.auxes.iter_mut().enumerate() {
        if inactive(app, crate::mixer::AUX + k) {
            a.inserts.clear();
        }
    }
}

pub const COMMANDS: &[&str] = &["Activate Plug-ins"];

#[cfg(test)]
mod tests {
    use super::*;

    fn app() -> App {
        let mut a = crate::tm::test_app();
        a.proj.0.insert(KEY.into(), "1".into());
        let p = a.project.as_mut().unwrap();
        p.tracks.truncate(3);
        for t in p.tracks.iter_mut() {
            t.extra.set.off = false;
            t.extra.set.frozen = false;
        }
        p.tracks[1].regions.clear();
        p.tracks[2].regions.clear();
        a.selected_track = Some(0);
        a.armed.clear();
        a.monitoring.clear();
        a
    }

    #[test]
    fn only_needed_strips_load_and_triggers_load_the_rest() {
        let mut a = app();
        assert!(!a.project.as_ref().unwrap().tracks[0].regions.is_empty(), "demo track 0 has regions");
        after_open(&mut a);
        assert!(!inactive(&a, 0), "focused track with regions");
        assert!(inactive(&a, 1) && inactive(&a, 2), "empty tracks stay unloaded");
        // the engine builds nothing for them
        let e = a.engine.lock().unwrap();
        assert!(e.tracks[1].instrument.is_none() && e.tracks[1].inserts.is_empty());
        drop(e);
        // selecting a track loads it
        a.selected_track = Some(1);
        frame(&mut a);
        assert!(!inactive(&a, 1));
        // a new region loads track 2
        let r = a.project.as_ref().unwrap().tracks[0].regions[0].clone();
        a.project.as_mut().unwrap().tracks[2].regions.push(r);
        frame(&mut a);
        assert!(!inactive(&a, 2));
    }

    #[test]
    fn record_enable_click_and_off_tracks() {
        let mut a = app();
        a.project.as_mut().unwrap().tracks[2].extra.set.off = true;
        after_open(&mut a);
        a.armed.insert(1);
        frame(&mut a);
        assert!(!inactive(&a, 1), "record enabling loads");
        assert!(!activate(&mut a, 2), "a track turned off never loads");
        assert!(inactive(&a, 2));
        a.project.as_mut().unwrap().tracks[2].extra.set.off = false;
        assert!(activate(&mut a, 2), "Activate Plug-ins / a click loads it");
        assert!(!inactive(&a, 2));
    }

    #[test]
    fn frozen_tracks_and_setting_off() {
        let mut a = app();
        a.project.as_mut().unwrap().tracks[0].extra.set.frozen = true;
        a.selected_track = None;
        after_open(&mut a);
        assert!(inactive(&a, 0), "frozen tracks play their file: no plug-ins");
        a.project.as_mut().unwrap().tracks[0].extra.set.frozen = false;
        frame(&mut a);
        assert!(!inactive(&a, 0), "unfreezing loads");
        // with the setting off nothing goes inactive
        let mut b = app();
        b.proj.0.remove(KEY);
        after_open(&mut b);
        assert!(!inactive(&b, 1));
    }

    #[test]
    fn self_generating_plugins_count_as_needed() {
        let mut a = app();
        a.project.as_mut().unwrap().tracks[1].plugins.push(lg_core::plugin::Plugin { name: "Test Oscillator".into(), preset: String::new(), params: Vec::new(), channel: 0, slot: 3, bypass: false, format: 0, state: None });
        after_open(&mut a);
        assert!(!inactive(&a, 1));
    }
}
