//! The Smart Controls Arpeggiator button as Logic's: turning it on inserts the Arpeggiator MIDI
//! plug-in in the channel strip's MIDI FX slots (off: the plug-in is bypassed), and its pop-up
//! preset pop-up (Note Order, Rate, Octave Range, Open Arpeggiator…) edits that plug-in.

#[allow(unused_imports)]
use crate::menuscroll::{PopupFit as _, ResponseFit as _, UiFit as _};
use lg_core::regions::MidiFxSlot;
use lg_dsp::midifx::{self, arp};

use crate::app::App;

pub const COMMANDS: &[&str] = &["Open Arpeggiator"];

const NAME: &str = "Arpeggiator";

fn slots(app: &App, t: usize) -> &[MidiFxSlot] {
    app.project.as_ref().and_then(|p| p.tracks.get(t)).map(|tr| tr.extra.midi_fx.as_slice()).unwrap_or(&[])
}

/// The track's Arpeggiator slot (the first one).
pub fn slot_of(app: &App, t: usize) -> Option<usize> {
    slots(app, t).iter().position(|s| s.name == NAME)
}

/// The button is lit: an Arpeggiator plug-in is on in the MIDI FX slots.
pub fn is_on(app: &App, t: usize) -> bool {
    slots(app, t).iter().any(|s| s.name == NAME && !s.bypass)
}

/// Turning the Arpeggiator on or off in a slot list: inserts the plug-in when there is none,
/// otherwise flips its bypass. Returns whether it is on now.
pub fn toggled(slots: &mut Vec<MidiFxSlot>) -> bool {
    match slots.iter_mut().find(|s| s.name == NAME) {
        Some(s) => {
            s.bypass = !s.bypass;
            !s.bypass
        }
        None => {
            slots.push(crate::midifx::slot(NAME));
            true
        }
    }
}

/// The Arpeggiator button (Toggle Channel Strip Arpeggiator).
pub fn toggle(app: &mut App, t: usize) -> bool {
    let mut on = false;
    crate::midifx::edit_slots(app, t, "Arpeggiator", |s| on = toggled(s));
    // the channel's own arpeggiator stays off: the plug-in does the arpeggiating
    if let Some(a) = app.sc.arps.get_mut(&t) {
        a.on = false;
    }
    app.load_engine();
    on
}

/// Open Arpeggiator: the plug-in's window (inserted first when the track has none).
pub fn open(app: &mut App, t: usize) {
    if slot_of(app, t).is_none() {
        crate::midifx::edit_slots(app, t, "Arpeggiator", |s| s.push(crate::midifx::slot(NAME)));
        app.load_engine();
    }
    app.mfx.window = slot_of(app, t).map(|k| (t, k));
}

fn value(app: &App, t: usize, id: u32) -> f32 {
    let def = midifx::defaults(NAME);
    slot_of(app, t).and_then(|k| slots(app, t)[k].values.get(id as usize).copied()).or_else(|| def.get(id as usize).copied()).unwrap_or(0.0)
}

/// Sets a parameter of the track's Arpeggiator (inserted and turned on when needed).
pub fn set(app: &mut App, t: usize, id: u32, v: f32) {
    crate::midifx::edit_slots(app, t, "Arpeggiator", |slots| set_in(slots, id, v));
    app.load_engine();
}

fn set_in(slots: &mut Vec<MidiFxSlot>, id: u32, v: f32) {
    if !slots.iter().any(|s| s.name == NAME) {
        slots.push(crate::midifx::slot(NAME));
    }
    if let Some(s) = slots.iter_mut().find(|s| s.name == NAME) {
        s.bypass = false;
        if s.values.len() <= id as usize {
            s.values.resize(id as usize + 1, 0.0);
        }
        s.values[id as usize] = v;
    }
}

/// The Arpeggiator's preset pop-up menu (shown while it's on), Logic 13's items in its order
/// (ARP-MENU.txt from the Mac): Note Order ▸, Rate ▸ (22 rates, longest first), Octave Range ▸,
/// then Open Arpeggiator…. (Logic lists its factory arpeggio presets after that; their patterns
/// are Apple's and not in Studio, so the list is left out.)
pub fn menu(app: &mut App, ui: &mut egui::Ui, t: usize) {
    ui.set_min_width(210.0);
    let pick = |ui: &mut egui::Ui, on: bool, name: &str| ui.add(egui::Button::selectable(on, name)).clicked();
    let order = value(app, t, arp::ORDER).round() as usize;
    ui.menu_button_fit("Note Order", |ui| {
        for (k, n) in arp::ORDER_MENU.iter().enumerate() {
            if pick(ui, k == order, n) {
                set(app, t, arp::ORDER, k as f32);
                ui.close();
            }
        }
    });
    let rate = value(app, t, arp::RATE).round() as usize;
    ui.menu_button_fit("Rate", |ui| {
        for (n, k) in arp::RATE_MENU {
            if pick(ui, k == rate, n) {
                set(app, t, arp::RATE, k as f32);
                ui.close();
            }
        }
    });
    let range = value(app, t, arp::RANGE).round() as usize;
    ui.menu_button_fit("Octave Range", |ui| {
        for k in 0..4 {
            if pick(ui, k == range, &(k + 1).to_string()) {
                set(app, t, arp::RANGE, k as f32);
                ui.close();
            }
        }
    });
    ui.separator();
    if ui.button("Open Arpeggiator…").clicked() {
        open(app, t);
        ui.close();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn menu_lists_logic_rates_longest_first() {
        assert_eq!(arp::RATE_MENU.len(), 22);
        assert_eq!((arp::RATE_MENU[0].0, arp::RATE_MENU[12].0, arp::RATE_MENU[21].0), ("1/1", "1/16", "1/128"));
        // each rate once, and the default (1/16, as Logic's ✓) is the plug-in's default
        let mut k: Vec<usize> = arp::RATE_MENU.iter().map(|m| m.1).collect();
        k.sort();
        assert_eq!(k, (0..22).collect::<Vec<_>>());
        assert_eq!(arp::RATE_MENU[12].1, midifx::defaults(NAME)[arp::RATE as usize] as usize);
        assert_eq!(arp::ORDER_MENU[2], "Up & Down");
    }

    #[test]
    fn the_button_inserts_then_bypasses_the_plug_in() {
        let mut s = Vec::new();
        assert!(toggled(&mut s), "on: inserted");
        assert_eq!(s.len(), 1);
        assert_eq!(s[0].name, "Arpeggiator");
        assert!(!toggled(&mut s), "off: bypassed, kept");
        assert!(s[0].bypass && s.len() == 1);
        assert!(toggled(&mut s));
        assert!(!s[0].bypass);
    }

    #[test]
    fn open_and_quick_settings_work_on_the_track_plug_in() {
        let mut app = crate::tm::test_app();
        let t = app.project.as_ref().unwrap().tracks.iter().position(|tr| tr.kind == lg_core::TrackKind::Instrument).unwrap_or(0);
        assert!(!is_on(&app, t));
        open(&mut app, t);
        let k = slot_of(&app, t).expect("Open Arpeggiator inserts it");
        assert_eq!(app.mfx.window, Some((t, k)));
        set(&mut app, t, arp::ORDER, 2.0);
        assert_eq!(value(&app, t, arp::ORDER), 2.0);
        assert!(is_on(&app, t));
        assert!(!toggle(&mut app, t));
        assert!(!is_on(&app, t));
        app.undo();
        assert!(is_on(&app, t), "undoable");
    }
}
