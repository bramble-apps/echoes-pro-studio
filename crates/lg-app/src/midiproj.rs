//! MIDI project settings ▸ General: Send After Loading Project (the used instruments' MIDI
//! settings, all fader values), SysEx with MIDI Thru function, and Instrument Without MIDI Thru
//! Function (a destination whose tracks pass no MIDI through when played). Logic's rule that a
//! MIDI track passes MIDI thru only while its Record Enable button is on lives here too.

use crate::app::App;
use crate::projsettings::{set, Values};
use lg_core::environment::Kind;

pub const KEY_NO_THRU: &str = "MIDI / General / Instrument Without MIDI Thru Function";
pub const KEY_SEND_INSTRUMENTS: &str = "MIDI / General / Send After Loading Project: Used instrument MIDI settings";
pub const KEY_SEND_FADERS: &str = "MIDI / General / Send After Loading Project: All fader values";
pub const KEY_SYSEX_THRU: &str = "MIDI / General / SysEx with MIDI Thru function";
pub const NOT_ASSIGNED: &str = "Not Assigned";
pub const FOLDER: &str = "(Folder)";

pub fn default_of(k: &str) -> Option<&'static str> {
    match k {
        KEY_NO_THRU => Some(NOT_ASSIGNED),
        KEY_SEND_INSTRUMENTS | KEY_SEND_FADERS => Some("0"),
        _ => None,
    }
}

/// The choices of the Instrument Without MIDI Thru Function menu: Not Assigned, (Folder) and
/// every instrument object of the Environment.
pub fn choices(names: &[String]) -> Vec<String> {
    let mut v = vec![NOT_ASSIGNED.to_string(), FOLDER.to_string()];
    v.extend(names.iter().cloned());
    v
}

fn instrument_names(app: &App) -> Vec<String> {
    let mut v: Vec<String> = Vec::new();
    for o in app.hub.env.env.objects.iter().filter(|o| matches!(o.kind, Kind::Instrument | Kind::MultiInstrument | Kind::MappedInstrument)) {
        if !v.contains(&o.name) {
            v.push(o.name.clone());
        }
    }
    v
}

/// The Environment instrument object a track plays: its MIDI port and channel match the
/// track's External MIDI destination.
fn destination_matches(app: &App, t: usize, name: &str) -> bool {
    let Some(ext) = app.project.as_ref().and_then(|p| p.tracks.get(t)).and_then(|tr| tr.extra.set.external.clone()) else { return false };
    app.hub.env.env.objects.iter().filter(|o| o.name == name && matches!(o.kind, Kind::Instrument | Kind::MultiInstrument | Kind::MappedInstrument)).any(|o| {
        let ch = o.params.get("ch").copied().unwrap_or(1);
        let port_ok = o.port == "*" || o.port == ext.port || (o.port.is_empty() && ext.port.is_empty());
        port_ok && (ch == 0 || ch == ext.channel as i32)
    })
}

/// Whether notes played live on track `t` pass through to its instrument. An External MIDI
/// track passes MIDI thru only while it is record-enabled; a track whose destination is the
/// project's Instrument Without MIDI Thru Function passes none.
pub fn thru_allowed(app: &App, t: usize) -> bool {
    let external = app.project.as_ref().and_then(|p| p.tracks.get(t)).is_some_and(|tr| tr.extra.set.external.is_some());
    if external && !app.armed.contains(&t) {
        return false;
    }
    let chosen = app.proj.get(KEY_NO_THRU);
    if chosen == NOT_ASSIGNED || chosen == FOLDER {
        return true;
    }
    !destination_matches(app, t, &chosen)
}

/// A SysEx message came in: with SysEx with MIDI Thru function on, it goes out to every port.
pub fn sysex_in(app: &App, bytes: &[u8]) {
    if bytes.first() == Some(&0xF0) && app.proj.on(KEY_SYSEX_THRU) {
        app.hub.outs.send("*", bytes);
    }
}

/// A project opened: Send After Loading Project.
pub fn after_open(app: &mut App) {
    if app.automated {
        return;
    }
    if app.proj.on(KEY_SEND_INSTRUMENTS) {
        crate::mixwin::send_all_midi(app);
    }
    if app.proj.on(KEY_SEND_FADERS) {
        let ctx = app.ctx.clone();
        crate::envwin::send_all_faders(app, &ctx);
    }
}

/// The Instrument Without MIDI Thru Function menu (the pane draws it after the checkboxes).
pub fn pane(app: &mut App, ui: &mut egui::Ui) {
    let names = instrument_names(app);
    let cur = app.proj.get(KEY_NO_THRU);
    ui.horizontal(|ui| {
        ui.label("Instrument Without MIDI Thru Function:");
        egui::ComboBox::from_id_salt("ps-no-thru").selected_text(&cur).width(200.0).show_ui(ui, |ui| {
            for c in choices(&names) {
                if ui.selectable_label(cur == c, &c).clicked() {
                    set(&mut app.proj, KEY_NO_THRU, &c);
                }
            }
        });
    });
    ui.label(egui::RichText::new("Tracks playing that instrument pass no MIDI through when played. A MIDI track passes MIDI thru only while its Record Enable button is on.").small().color(crate::look::text_dim()));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn menu_lists_not_assigned_folder_and_instruments() {
        let c = choices(&["Piano".to_string(), "Synth".to_string()]);
        assert_eq!(c, vec!["Not Assigned", "(Folder)", "Piano", "Synth"]);
        assert_eq!(default_of(KEY_NO_THRU), Some(NOT_ASSIGNED));
        assert_eq!(Values::default().get(KEY_SEND_FADERS), "0");
        assert_eq!(Values::default().get(KEY_NO_THRU), "Not Assigned");
    }
}
