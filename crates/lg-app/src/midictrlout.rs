//! External MIDI tracks: their regions' controllers, pitch bend, aftertouch and program changes
//! (with the bank select set in the Event List, controller 32 before the program change) go to
//! the track's MIDI destination as the playhead passes them, on the track's channel, so program
//! changes select patches on the connected device. At a play start or a locate they are chased
//! as Project Settings ▸ MIDI ▸ Chase says (the last of each kind before the start point), with
//! the most recent System Exclusive message when Chase System Exclusive is on. (Software
//! instrument tracks get the same through the engine: midifx.rs, chase.rs.)

use lg_dsp::midifx::Msg;

use crate::app::App;

/// A message as bytes on MIDI channel `ch` (0-15).
pub fn bytes(m: &Msg, ch: u8) -> Option<Vec<u8>> {
    let ch = ch & 15;
    Some(match *m {
        Msg::Cc { num, val, .. } => vec![0xB0 | ch, num & 127, val & 127],
        Msg::Bend { val, .. } => {
            let v = (val as i32 + 8192).clamp(0, 16383) as u16;
            vec![0xE0 | ch, (v & 127) as u8, (v >> 7) as u8]
        }
        Msg::Pressure { val, .. } => vec![0xD0 | ch, val & 127],
        Msg::PolyAt { pitch, val, .. } => vec![0xA0 | ch, pitch & 127, val & 127],
        Msg::Program { num, .. } => vec![0xC0 | ch, num & 127],
        _ => return None,
    })
}

/// A message's own channel.
fn msg_channel(m: &Msg) -> Option<u8> {
    match *m {
        Msg::Cc { ch, .. } | Msg::Bend { ch, .. } | Msg::Pressure { ch, .. } | Msg::PolyAt { ch, .. } | Msg::Program { ch, .. } => Some(ch),
        _ => None,
    }
}

/// The external MIDI tracks that play: (track, port, channel 0-15).
fn externals(app: &App) -> Vec<(usize, String, u8)> {
    let Some(p) = app.project.as_ref() else { return Vec::new() };
    p.tracks.iter().enumerate().filter(|(_, t)| !t.mute && !t.extra.set.off).filter_map(|(i, t)| {
        let e = t.extra.set.external.as_ref()?;
        Some((i, e.port.clone(), e.channel.saturating_sub(1)))
    }).collect()
}

fn controls(app: &App, t: usize) -> Vec<(u32, Msg)> {
    let Some(p) = app.project.as_ref() else { return Vec::new() };
    let song_end = p.tracks.iter().flat_map(|t| t.regions.iter().map(|r| r.start + r.length)).max().unwrap_or(0).max(64 * app.bar_ticks());
    crate::midifx::region_controls_with(&p.tracks[t], song_end, crate::projsettings::clip_length(&app.proj))
}

/// What goes out for external tracks between `from` and `to` (ticks) while playing; with
/// `chase`, what a play start or locate at `to` chases first. (port, bytes) in order.
pub fn due(app: &App, from: f64, to: f64, chase: bool) -> Vec<(String, Vec<u8>)> {
    let mut out = Vec::new();
    let cfg = crate::chase::Cfg::of(&app.proj);
    for (t, port, ch) in externals(app) {
        let cs = controls(app, t);
        // (an MPE region's controllers keep their member channels)
        let keep = app.project.as_ref().is_some_and(|p| p.tracks[t].regions.iter().any(lg_core::regions::multi_channel));
        let ch_of = |m: &Msg| if keep { msg_channel(m).unwrap_or(ch) } else { ch };
        if chase {
            if cfg.sysex {
                let tr = &app.project.as_ref().unwrap().tracks[t];
                let last = tr.regions.iter().filter(|r| !r.muted && r.audio.is_none()).flat_map(|r| r.ext.sysex.iter().filter(move |e| e.0 < r.length).map(move |e| (r.start + e.0, &e.1))).filter(|e| (e.0 as f64) < to).max_by_key(|e| e.0);
                if let Some((_, b)) = last {
                    out.push((port.clone(), b.clone()));
                }
            }
            for m in crate::chase::events(&cs, to, &cfg) {
                out.extend(bytes(&m, ch_of(&m)).map(|b| (port.clone(), b)));
            }
            continue;
        }
        for (_, m) in cs.iter().filter(|c| (c.0 as f64) >= from && (c.0 as f64) < to) {
            out.extend(bytes(m, ch_of(m)).map(|b| (port.clone(), b)));
        }
    }
    out
}

/// Each frame (tm.rs, before the notes): the events the playhead passed; a start or a jump is
/// chased instead (more than two beats, or backwards: not playback).
pub fn frame(app: &mut App, was_playing: bool, from: f64, pos: f64) {
    if !app.playing() {
        return;
    }
    let jump = !was_playing || pos < from || pos - from > (lg_core::events::PPQ * 2) as f64;
    let out = if jump { due(app, pos, pos, true) } else { due(app, from, pos, false) };
    for (port, b) in out {
        crate::trackops::midi_send(app, &port, &b);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use lg_core::events::Control;

    fn app_with_external() -> App {
        let mut app = crate::tm::test_app();
        let p = app.project.as_mut().unwrap();
        p.tracks.truncate(0);
        let mut t = lg_core::Track::new("Synth", lg_core::TrackKind::Instrument);
        t.extra.set.external = Some(lg_core::trackmix::External { port: "Synth Port".into(), channel: 3, ..Default::default() });
        let mut r = lg_core::Region { name: String::new(), start: 0, length: 3840, notes: Vec::new(), audio: None, muted: false, source: None, origin: None, props: Default::default(), ext: Default::default() };
        // program 10 with bank 2 at 480; controller 7 at 960 and 1920; a SysEx at 100
        r.ext.events.push(Control { kind: 0xC0, channel: 0, pos: 480, number: 10, value: crate::roll8::bank_value(Some(2)) });
        r.ext.events.push(Control { kind: 0xB0, channel: 0, pos: 960, number: 7, value: 90 });
        r.ext.events.push(Control { kind: 0xB0, channel: 0, pos: 1920, number: 7, value: 50 });
        r.ext.sysex.push((100, vec![0xF0, 0x7E, 0x01, 0xF7]));
        t.regions.push(r);
        p.tracks.push(t);
        app
    }

    #[test]
    fn program_changes_go_out_with_their_bank_select_on_the_track_channel() {
        let app = app_with_external();
        let out = due(&app, 0.0, 1000.0, false);
        assert_eq!(out, vec![("Synth Port".to_string(), vec![0xB2, 32, 2]), ("Synth Port".to_string(), vec![0xC2, 10]), ("Synth Port".to_string(), vec![0xB2, 7, 90])]);
    }

    #[test]
    fn a_locate_chases_the_last_of_each_kind() {
        let mut app = app_with_external();
        for k in ["Program Change", "Control Changes", "0-15", "All Other", "System Exclusive"] {
            app.proj.0.insert(format!("MIDI / Chase / {k}"), "1".into());
        }
        let out: Vec<Vec<u8>> = due(&app, 3000.0, 3000.0, true).into_iter().map(|x| x.1).collect();
        assert!(out.contains(&vec![0xF0, 0x7E, 0x01, 0xF7]), "{out:?}");
        let pc = out.iter().position(|b| b[0] == 0xC2).unwrap();
        assert_eq!(out[pc - 1], vec![0xB2, 32, 2], "the bank select comes with the program change");
        assert!(out.contains(&vec![0xB2, 7, 50]) && !out.contains(&vec![0xB2, 7, 90]));
    }
}
