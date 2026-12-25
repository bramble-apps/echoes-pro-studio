//! Internal MIDI In, the app side: the Track inspector's Internal MIDI In pop-up (MIDI to Track,
//! Instrument Input, Instrument Output submenus) and its Record pop-up, the routes handed to the
//! engine (intmidi.rs), the placing of what receiving tracks recorded, and which MIDI input a
//! track listens to (its MIDI Input pop-up, including Bramble Studio Virtual In).
//!
//! The setting is project data (lg-core trackmix MidiSet: internal_in = the sending track's id,
//! internal_tap, record_both), saved with the track's settings; edits are undoable.

#[allow(unused_imports)]
use crate::menuscroll::{PopupFit as _, ResponseFit as _, UiFit as _};
use std::sync::atomic::{AtomicUsize, Ordering};

use egui::{pos2, vec2, Align2, Rect, Sense};
use lg_core::events::Note;
use lg_core::trackmix::MidiTap;
use lg_core::TrackKind;

use crate::app::App;
use crate::intmidi::Route;
use crate::look;

/// The Logic names this file runs (the inspector pop-ups' items).
pub const COMMANDS: &[&str] = &["Internal MIDI In", "MIDI to Track", "Instrument Input", "Instrument Output", "Record MIDI to Track Here"];

/// Where the MIDI being handled came from: an input port's index, the virtual input
/// (usize::MAX) or Musical Typing / the onscreen keyboard (the default).
pub const TYPING: usize = usize::MAX - 1;
pub const VIRTUAL: usize = usize::MAX;
static PORT: AtomicUsize = AtomicUsize::new(TYPING);

pub fn set_port(port: usize) {
    PORT.store(port, Ordering::Relaxed);
}

/// The input the MIDI being handled came from.
pub fn port() -> usize {
    PORT.load(Ordering::Relaxed)
}

/// The MIDI Input pop-up's name for a stored value (Studio's virtual input, as live.rs names its port).
pub fn input_label(stored: &str) -> String {
    if stored == "Virtual In" {
        "Bramble Studio Virtual In".to_string()
    } else {
        crate::live::port_label(stored)
    }
}

/// Does a track whose MIDI Input pop-up says `input` listen to MIDI from `port`?
pub fn input_accepts(input: &str, port: usize, names: &[String]) -> bool {
    match input {
        "Off" => false,
        "Musical Typing" => port == TYPING,
        "Virtual In" => port == VIRTUAL,
        "All" | "" => true,
        name => names.get(port).is_some_and(|n| n == name),
    }
}

/// Live MIDI (keys, a keyboard, another app) doesn't reach track `t`: its MIDI Input is another
/// source, or its Record pop-up says Internal MIDI In only.
pub fn live_blocked(app: &App, t: usize) -> bool {
    let Some(set) = crate::tm::set(app, t) else { return false };
    if set.midi.internal_in.is_some() && !set.midi.record_both {
        return true;
    }
    !input_accepts(&set.midi.input, PORT.load(Ordering::Relaxed), &app.live.input_names)
}

/// One entry of a submenu.
#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub track: usize,
    pub id: u64,
    pub label: String,
}

#[derive(Default, Debug, PartialEq)]
pub struct Sources {
    pub to_track: Vec<Entry>,
    pub input: Vec<Entry>,
    pub output: Vec<Entry>,
}

fn entry(app: &App, i: usize, with_instrument: bool) -> Option<Entry> {
    let tr = app.project.as_ref()?.tracks.get(i)?;
    let mut label = format!("{} {}", i + 1, tr.name);
    if with_instrument {
        if let Some(n) = app.instrument_for(i) {
            label = format!("{label} ({n})");
        }
    }
    Some(Entry { track: i, id: tr.extra.id, label })
}

/// The tracks the receiver `to` can take MIDI from, per submenu.
pub fn sources(app: &App, to: usize) -> Sources {
    let mut s = Sources::default();
    let Some(p) = app.project.as_ref() else { return s };
    let sends: Vec<bool> = match app.engine.lock() {
        Ok(e) => (0..p.tracks.len()).map(|i| e.units.get(i).and_then(|u| u.instrument.as_ref()).is_some_and(|x| x.sends_midi())).collect(),
        Err(_) => vec![false; p.tracks.len()],
    };
    for (i, tr) in p.tracks.iter().enumerate() {
        // (software instrument tracks only: not audio, not External MIDI)
        if i == to || tr.kind == TrackKind::Audio || tr.extra.set.external.is_some() {
            continue;
        }
        if tr.extra.midi_fx.iter().any(|x| x.name == lg_dsp::midifx::RECORD_HERE) {
            s.to_track.extend(entry(app, i, false));
        }
        if app.instrument_for(i).is_some() {
            s.input.extend(entry(app, i, true));
        }
        if sends[i] {
            s.output.extend(entry(app, i, true));
        }
    }
    s
}

/// The routes the project's tracks ask for, as engine indices.
pub fn routes(app: &App) -> Vec<Route> {
    let Some(p) = app.project.as_ref() else { return Vec::new() };
    let mut v = Vec::new();
    for (to, tr) in p.tracks.iter().enumerate() {
        let m = &tr.extra.set.midi;
        if tr.kind == TrackKind::Audio {
            continue;
        }
        let Some(id) = m.internal_in else { continue };
        if let Some(from) = p.tracks.iter().position(|x| x.extra.id == id) {
            v.push(Route { from, to, tap: m.internal_tap, channel: m.in_channel });
        }
    }
    v
}

/// Each frame: the routes, who plays (record-enabled or input-monitored) and who records, to the
/// engine.
pub fn sync(app: &mut App) {
    let Some(p) = app.project.as_ref() else { return };
    let r = routes(app);
    let is_midi = |t: &usize| p.tracks.get(*t).is_some_and(|x| x.kind != TrackKind::Audio);
    let mut listening: Vec<usize> = app.armed.iter().chain(app.monitoring.iter()).copied().filter(is_midi).collect();
    listening.sort_unstable();
    listening.dedup();
    let mut recording: Vec<usize> = if app.rec.session.is_some() { app.armed.iter().copied().filter(is_midi).collect() } else { Vec::new() };
    recording.sort_unstable();
    let has_routes = if app.ui_snap.valid {
        app.ui_snap.imidi_has_routes
    } else {
        !app.engine_lock().imidi.routes().is_empty()
    };
    if r.is_empty() && recording.is_empty() && !has_routes {
        return;
    }
    let next_has_routes = !r.is_empty();
    app.engine_lock().imidi.set(r, listening, recording);
    if app.ui_snap.valid {
        app.ui_snap.imidi_has_routes = next_has_routes;
    }
}

/// The notes the receiving tracks recorded (from where recording began, inside the punch range).
pub fn take(app: &mut App, from: f64, punch: Option<(u32, u32)>) -> Vec<(usize, Vec<Note>)> {
    let end = app.position();
    let mut v = app.engine_lock().imidi.take_notes(end);
    for (_, n) in &mut v {
        n.retain(|x| x.pos as f64 >= from - 1.0 && punch.is_none_or(|(a, b)| x.pos >= a && x.pos < b));
    }
    v.retain(|x| !x.1.is_empty());
    v
}

/// Puts what the receiving tracks recorded on them, as MIDI regions.
pub fn place(app: &mut App, takes: Vec<(usize, Vec<Note>)>, from: f64, cycle: Option<(u32, u32)>, punch: Option<(u32, u32)>) {
    let bar = app.bar_ticks();
    for (t, notes) in takes {
        let range = if let Some((a, b)) = punch {
            (a, b)
        } else if let Some(c) = cycle {
            c
        } else {
            let first = notes.iter().map(|n| n.pos).min().unwrap_or(from as u32);
            let end = notes.iter().map(|n| n.pos + n.len).max().unwrap_or(first + 1);
            let start = ((from as u32).min(first) / bar) * bar;
            (start, start + end.saturating_sub(start).div_ceil(bar).max(1) * bar)
        };
        crate::recording::place_midi(app, t, vec![notes], range, false);
    }
}

fn tap_name(t: MidiTap) -> &'static str {
    match t {
        MidiTap::MidiToTrack => "MIDI to Track",
        MidiTap::InstrumentInput => "Instrument Input",
        MidiTap::InstrumentOutput => "Instrument Output",
    }
}

/// The text the pop-up shows for the receiver's current source.
pub fn source_text(app: &App, to: usize) -> String {
    let Some(set) = crate::tm::set(app, to) else { return "Off".into() };
    let Some(id) = set.midi.internal_in else { return "Off".into() };
    let Some((i, tr)) = app.project.as_ref().and_then(|p| p.tracks.iter().enumerate().find(|x| x.1.extra.id == id)) else { return "Off".into() };
    let with_ins = set.midi.internal_tap != MidiTap::MidiToTrack;
    let e = entry(app, i, with_ins).map_or(tr.name.clone(), |e| e.label);
    format!("{}: {e}", tap_name(set.midi.internal_tap))
}

/// The Internal MIDI In pop-up of the Track inspector's row in `r`: Off and the three submenus.
/// Returns the new source (track id and where it is tapped), or Some(None) for Off.
pub fn source_slot(app: &App, ui: &mut egui::Ui, r: Rect, id: egui::Id, to: usize) -> Option<Option<(u64, MidiTap)>> {
    let resp = ui.interact(r, id, Sense::click());
    if resp.hovered() {
        ui.painter().rect_filled(r, 3.0, look::group_bg());
    }
    let text = source_text(app, to);
    let (shown, _) = crate::widgets::fit_label(ui.painter(), &text, r.width() - 22.0, 12.0);
    ui.painter().text(pos2(r.max.x - 16.0, r.center().y), Align2::RIGHT_CENTER, shown, look::regular(12.0), look::text());
    let m = pos2(r.max.x - 7.0, r.center().y);
    for dy in [-2.5f32, 2.5] {
        let s = dy.signum();
        ui.painter().line_segment([m + vec2(-3.0, dy - s * 1.5), m + vec2(0.0, dy + s * 1.5)], egui::Stroke::new(1.2, look::text_dim()));
        ui.painter().line_segment([m + vec2(0.0, dy + s * 1.5), m + vec2(3.0, dy - s * 1.5)], egui::Stroke::new(1.2, look::text_dim()));
    }
    let src = sources(app, to);
    let cur = crate::tm::set(app, to).map(|s| (s.midi.internal_in, s.midi.internal_tap));
    let mut out = None;
    egui::Popup::menu(&resp).show_fit(|ui| {
        ui.set_min_width(180.0);
        if ui.add(egui::Button::selectable(cur.is_none_or(|c| c.0.is_none()), "Off")).clicked() {
            out = Some(None);
            ui.close();
        }
        ui.separator();
        for (tap, list) in [(MidiTap::MidiToTrack, &src.to_track), (MidiTap::InstrumentInput, &src.input), (MidiTap::InstrumentOutput, &src.output)] {
            ui.menu_button_fit(tap_name(tap), |ui| {
                if list.is_empty() {
                    ui.add_enabled(false, egui::Button::new("No tracks"));
                }
                for e in list {
                    let on = cur.is_some_and(|c| c.0 == Some(e.id) && c.1 == tap);
                    if ui.add(egui::Button::selectable(on, &e.label)).clicked() {
                        out = Some(Some((e.id, tap)));
                        ui.close();
                    }
                }
            });
        }
    });
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_midi_input_popup_picks_which_source_a_track_hears() {
        let names = vec!["Keystation".to_string(), "Pad".to_string()];
        assert!(input_accepts("All", 1, &names) && input_accepts("All", VIRTUAL, &names) && input_accepts("All", TYPING, &names));
        assert!(!input_accepts("Off", 0, &names));
        assert!(input_accepts("Virtual In", VIRTUAL, &names) && !input_accepts("Virtual In", 0, &names) && !input_accepts("Virtual In", TYPING, &names));
        assert!(input_accepts("Pad", 1, &names) && !input_accepts("Pad", 0, &names) && !input_accepts("Pad", VIRTUAL, &names));
        assert!(input_accepts("Musical Typing", TYPING, &names) && !input_accepts("Musical Typing", 0, &names));
    }

    #[test]
    fn the_virtual_input_is_called_logic_pro_virtual_in() {
        assert_eq!(input_label("Virtual In"), "Bramble Studio Virtual In");
        assert_eq!(input_label("Launchkey Mini:Launchkey Mini MIDI 1 20:0"), "Launchkey Mini MIDI 1");
    }

    fn app3() -> App {
        let mut app = crate::tm::test_app();
        let p = app.project.as_mut().unwrap();
        p.tracks.truncate(0);
        for k in 0..3 {
            let mut t = lg_core::Track::new(&format!("T{k}"), TrackKind::Instrument);
            t.extra.id = 10 + k as u64;
            let mut r = lg_core::Region { name: "r".into(), start: 0, length: 3840, notes: Vec::new(), audio: None, muted: false, source: None, origin: None, props: Default::default(), ext: Default::default() };
            r.notes.push(Note { channel: 0, pitch: 60 + k as u8, velocity: 100, pos: 100 * k as u32, len: 200, muted: false });
            t.regions.push(r);
            p.tracks.push(t);
        }
        let mut a = lg_core::Track::new("Vox", TrackKind::Audio);
        a.extra.id = 20;
        p.tracks.push(a);
        app.programs = vec![0; 4];
        app.after_edit();
        app
    }

    #[test]
    fn the_submenus_list_the_right_tracks_by_number_and_name() {
        let mut app = app3();
        // track 1 has a Record MIDI to Track Here slot
        app.project.as_mut().unwrap().tracks[0].extra.midi_fx.push(lg_core::regions::MidiFxSlot { name: lg_dsp::midifx::RECORD_HERE.into(), values: Vec::new(), bypass: false });
        app.load_engine();
        let s = sources(&app, 2);
        assert_eq!(s.to_track.iter().map(|e| e.label.as_str()).collect::<Vec<_>>(), ["1 T0"]);
        // Instrument Input: instrument tracks with an instrument (their plug-in's name after), never audio
        assert_eq!(s.input.iter().map(|e| e.track).collect::<Vec<_>>(), [0, 1]);
        assert!(s.input[0].label.starts_with("1 T0 (") && s.input[0].label.ends_with(')'), "{}", s.input[0].label);
        // no built-in instrument sends MIDI
        assert!(s.output.is_empty());
        // the receiver itself is never offered
        assert!(sources(&app, 0).input.iter().all(|e| e.track != 0));
    }

    #[test]
    fn a_receiving_track_records_what_a_sender_plays_and_it_is_saved() {
        let mut app = app3();
        {
            let m = &mut crate::tm::set_mut(&mut app, 2).unwrap().midi;
            m.internal_in = Some(10);
            m.internal_tap = MidiTap::InstrumentInput;
            m.record_both = false;
        }
        assert_eq!(routes(&app), vec![Route { from: 0, to: 2, tap: MidiTap::InstrumentInput, channel: 0 }]);
        // saved with the track's settings
        let line = crate::tm::set(&app, 2).unwrap().to_line();
        assert_eq!(lg_core::trackmix::TrackSet::from_line(&line).midi.internal_in, Some(10));
        assert_eq!(source_text(&app, 2), "Instrument Input: 1 T0 (".to_string() + &app.instrument_for(0).unwrap() + ")");
        // record-enabled receiver; Internal MIDI In only: live keys don't reach it
        app.armed.insert(2);
        assert!(live_blocked(&app, 2));
        app.load_engine();
        sync(&mut app);
        {
            let mut e = app.engine_lock();
            let (r, l) = (e.imidi.routes().to_vec(), vec![2]);
            e.imidi.set(r, l.clone(), l);
            e.playing = true;
            let mut buf = vec![0f32; 128];
            while e.pos < 600.0 {
                e.render(&mut buf);
            }
        }
        let takes = take(&mut app, 0.0, None);
        assert_eq!(takes.len(), 1);
        assert_eq!((takes[0].0, takes[0].1[0].pitch), (2, 60));
        place(&mut app, takes, 0.0, None, None);
        let notes: Vec<u8> = app.project.as_ref().unwrap().tracks[2].regions.iter().flat_map(|r| r.notes.iter().map(|n| n.pitch)).collect();
        assert!(notes.contains(&60), "{notes:?}");
        // no loop through itself: routes where the receiver is its own sender are dropped
        crate::tm::set_mut(&mut app, 0).unwrap().midi.internal_in = Some(12);
        crate::tm::set_mut(&mut app, 2).unwrap().midi.internal_in = Some(10);
        assert_eq!(routes(&app).len(), 2);
        app.engine_lock().imidi.set(routes(&app), vec![0, 2], vec![]);
        assert_eq!(app.engine_lock().imidi.routes().len(), 1);
    }
}
