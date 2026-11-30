//! Settings ▸ Control Surfaces ▸ MIDI Controllers, as Logic's automatic assignment for USB MIDI
//! controllers works. Logic reads a Lua script per controller; Studio carries built-in device
//! profiles instead (the same idea: the device is recognised by its port, and its knobs, faders
//! and buttons get assignments). The first time a known controller is connected a dialog asks
//! whether to use it as a control surface (Auto Assign / No); the answer is the device's Auto
//! checkbox in the MIDI Controllers pane, where the device is listed with its manufacturer and
//! model (dimmed while it is offline). Auto on: the profile's assignments are made at once in a
//! top-level modeless zone named after the device (always active, Control Surface Group 1),
//! leaving assignments the user made alone, and the profile's MIDI start-up message is sent;
//! Auto off: the profile's untouched assignments go (ones the user changed stay) and its closing
//! message is sent. Knobs go to the Smart Controls' knob screen controls (on a device with only
//! faders, the faders do), a single fader labelled Volume to the selected strip's volume,
//! buttons to on-screen buttons and key commands (transport, markers). Reset All Warnings
//! forgets every device, so the dialog shows again for the ones connected.

use crate::app::App;
use lg_core::ctrlsurf::{self as cs, Assignment, Class, Strip, StripParam, ValueMode};
use std::collections::BTreeSet;

pub const COMMANDS: &[&str] = &[];

/// What a control of a profile does.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Ctl {
    /// A knob: knob screen control n (0-based).
    Knob(u8),
    /// A fader: fader n of the bank (its volume), or knob screen control n on a device
    /// without knobs.
    Fader(u8),
    /// The single fader labelled Volume: the selected channel strip's volume.
    Volume,
    /// A strip button of the bank: (n, 0 solo / 1 mute / 2 record enable).
    StripButton(u8, u8),
    /// A button running a key command.
    Command(&'static str),
}

/// A built-in device profile (Studio's stand-in for a controller's Lua script).
pub struct Profile {
    pub manufacturer: &'static str,
    pub model: &'static str,
    /// Lowercase parts of the port name that identify the device.
    pub ports: &'static [&'static str],
    /// (control name, Value Change message, what it does)
    pub controls: &'static [(&'static str, &'static str, Ctl)],
    /// MIDI sent when Auto turns on (the device's DAW mode) and when it turns off.
    pub start: &'static [u8],
    pub stop: &'static [u8],
}

const NANO2: &[(&str, &str, Ctl)] = &[
    ("Knob 1", "B0 10 Lo7", Ctl::Knob(0)), ("Knob 2", "B0 11 Lo7", Ctl::Knob(1)), ("Knob 3", "B0 12 Lo7", Ctl::Knob(2)), ("Knob 4", "B0 13 Lo7", Ctl::Knob(3)),
    ("Knob 5", "B0 14 Lo7", Ctl::Knob(4)), ("Knob 6", "B0 15 Lo7", Ctl::Knob(5)), ("Knob 7", "B0 16 Lo7", Ctl::Knob(6)), ("Knob 8", "B0 17 Lo7", Ctl::Knob(7)),
    ("Fader 1", "B0 00 Lo7", Ctl::Fader(0)), ("Fader 2", "B0 01 Lo7", Ctl::Fader(1)), ("Fader 3", "B0 02 Lo7", Ctl::Fader(2)), ("Fader 4", "B0 03 Lo7", Ctl::Fader(3)),
    ("Fader 5", "B0 04 Lo7", Ctl::Fader(4)), ("Fader 6", "B0 05 Lo7", Ctl::Fader(5)), ("Fader 7", "B0 06 Lo7", Ctl::Fader(6)), ("Fader 8", "B0 07 Lo7", Ctl::Fader(7)),
    ("S 1", "B0 20 7F", Ctl::StripButton(0, 0)), ("S 2", "B0 21 7F", Ctl::StripButton(1, 0)), ("S 3", "B0 22 7F", Ctl::StripButton(2, 0)), ("S 4", "B0 23 7F", Ctl::StripButton(3, 0)),
    ("M 1", "B0 30 7F", Ctl::StripButton(0, 1)), ("M 2", "B0 31 7F", Ctl::StripButton(1, 1)), ("M 3", "B0 32 7F", Ctl::StripButton(2, 1)), ("M 4", "B0 33 7F", Ctl::StripButton(3, 1)),
    ("R 1", "B0 40 7F", Ctl::StripButton(0, 2)), ("R 2", "B0 41 7F", Ctl::StripButton(1, 2)), ("R 3", "B0 42 7F", Ctl::StripButton(2, 2)), ("R 4", "B0 43 7F", Ctl::StripButton(3, 2)),
    ("Play", "B0 29 7F", Ctl::Command("Play")), ("Stop", "B0 2A 7F", Ctl::Command("Stop")), ("Rewind", "B0 2B 7F", Ctl::Command("Rewind")), ("Fast Forward", "B0 2C 7F", Ctl::Command("Forward")),
    ("Record", "B0 2D 7F", Ctl::Command("Record")), ("Cycle", "B0 2E 7F", Ctl::Command("Toggle Cycle Mode")),
    ("Marker Set", "B0 3C 7F", Ctl::Command("Create Marker")), ("Marker Previous", "B0 3D 7F", Ctl::Command("Go to Previous Marker")), ("Marker Next", "B0 3E 7F", Ctl::Command("Go to Next Marker")),
    ("Track Previous", "B0 3A 7F", Ctl::Command("Select Previous Track")), ("Track Next", "B0 3B 7F", Ctl::Command("Select Next Track")),
];
const MPK3: &[(&str, &str, Ctl)] = &[
    ("K1", "B0 46 Lo7", Ctl::Knob(0)), ("K2", "B0 47 Lo7", Ctl::Knob(1)), ("K3", "B0 48 Lo7", Ctl::Knob(2)), ("K4", "B0 49 Lo7", Ctl::Knob(3)),
    ("K5", "B0 4A Lo7", Ctl::Knob(4)), ("K6", "B0 4B Lo7", Ctl::Knob(5)), ("K7", "B0 4C Lo7", Ctl::Knob(6)), ("K8", "B0 4D Lo7", Ctl::Knob(7)),
];
const LKMINI3: &[(&str, &str, Ctl)] = &[
    ("Knob 1", "B0 15 Lo7", Ctl::Knob(0)), ("Knob 2", "B0 16 Lo7", Ctl::Knob(1)), ("Knob 3", "B0 17 Lo7", Ctl::Knob(2)), ("Knob 4", "B0 18 Lo7", Ctl::Knob(3)),
    ("Knob 5", "B0 19 Lo7", Ctl::Knob(4)), ("Knob 6", "B0 1A Lo7", Ctl::Knob(5)), ("Knob 7", "B0 1B Lo7", Ctl::Knob(6)), ("Knob 8", "B0 1C Lo7", Ctl::Knob(7)),
    ("Play", "BF 73 7F", Ctl::Command("Play or Stop")), ("Record", "BF 75 7F", Ctl::Command("Record")),
];
const KEYSTATION: &[(&str, &str, Ctl)] = &[("Volume", "B0 07 Lo7", Ctl::Volume)];
const FADERS8: &[(&str, &str, Ctl)] = &[
    ("Fader 1", "B0 03 Lo7", Ctl::Fader(0)), ("Fader 2", "B0 04 Lo7", Ctl::Fader(1)), ("Fader 3", "B0 05 Lo7", Ctl::Fader(2)), ("Fader 4", "B0 06 Lo7", Ctl::Fader(3)),
    ("Fader 5", "B0 07 Lo7", Ctl::Fader(4)), ("Fader 6", "B0 08 Lo7", Ctl::Fader(5)), ("Fader 7", "B0 09 Lo7", Ctl::Fader(6)), ("Fader 8", "B0 0A Lo7", Ctl::Fader(7)),
];

pub const PROFILES: &[Profile] = &[
    Profile { manufacturer: "KORG", model: "nanoKONTROL2", ports: &["nanokontrol2"], controls: NANO2, start: &[], stop: &[] },
    Profile { manufacturer: "Akai Professional", model: "MPK mini 3", ports: &["mpk mini 3", "mpk mini mk3", "mpkmini3"], controls: MPK3, start: &[], stop: &[] },
    // (Novation's DAW mode: note 12 on channel 16 on / off)
    Profile { manufacturer: "Novation", model: "Launchkey Mini MK3", ports: &["launchkey mini mk3"], controls: LKMINI3, start: &[0x9F, 0x0C, 0x7F], stop: &[0x9F, 0x0C, 0x00] },
    Profile { manufacturer: "M-Audio", model: "Keystation MK3", ports: &["keystation"], controls: KEYSTATION, start: &[], stop: &[] },
    Profile { manufacturer: "Doepfer", model: "Pocket Fader", ports: &["pocket fader"], controls: FADERS8, start: &[], stop: &[] },
];

const KEY: &str = "Control Surfaces / MIDI Controllers / ";

/// The profile a port belongs to.
pub fn profile_of(port: &str) -> Option<&'static Profile> {
    let p = port.to_lowercase();
    PROFILES.iter().find(|d| d.ports.iter().any(|x| p.contains(x)))
}

fn key_of(d: &Profile) -> String {
    format!("{KEY}{} {}", d.manufacturer, d.model)
}

/// A profile's assignments for its input port: a modeless zone named after the device.
pub fn assignments(d: &Profile, port: &str) -> Vec<Assignment> {
    let knobs = d.controls.iter().any(|c| matches!(c.2, Ctl::Knob(_)));
    d.controls.iter().map(|(name, msg, ctl)| {
        let class = match *ctl {
            Ctl::Knob(n) => Class::Global { param: "Smart Control".into(), number: n as i32 + 1 },
            // (a device with only faders: the faders take the knob screen controls)
            Ctl::Fader(n) if !knobs => Class::Global { param: "Smart Control".into(), number: n as i32 + 1 },
            Ctl::Fader(n) => Class::Strip { strip: Strip::FaderBank(n as i32), param: StripParam::Volume },
            Ctl::Volume => Class::Strip { strip: Strip::Selected, param: StripParam::Volume },
            Ctl::StripButton(n, k) => Class::Strip { strip: Strip::FaderBank(n as i32), param: [StripParam::Solo, StripParam::Mute, StripParam::RecordEnable][k as usize % 3].clone() },
            Ctl::Command(c) => Class::KeyCommand(c.into()),
        };
        let mut a = Assignment::learned(port, cs::parse_msg(msg), class);
        a.zone = d.model.to_string();
        a.mode = String::new();
        a.control_name = name.to_string();
        a.label = name.to_string();
        if matches!(ctl, Ctl::Command(_)) {
            a.value_mode = ValueMode::Direct;
        }
        a
    }).collect()
}

/// Auto on for a device: its assignments are made (not where the user has one for the same
/// control) and the start message sent.
pub fn auto_on(app: &mut App, d: &Profile, port: &str) {
    crate::surfaces::ensure_loaded(app);
    let a = &mut app.hub.surf.assign;
    if !a.zones.iter().any(|z| z.0 == d.model) {
        a.zones.insert(0, (d.model.to_string(), Vec::new()));
    }
    for x in assignments(d, port) {
        if !a.list.iter().any(|y| y.port == x.port && y.msg == x.msg) {
            a.list.push(x);
        }
    }
    if !d.start.is_empty() {
        app.hub.outs.send(port, d.start);
    }
    crate::surfaces::touched(app);
}

/// Auto off: the profile's assignments go, except ones the user has changed; the stop message
/// is sent.
pub fn auto_off(app: &mut App, d: &Profile, port: &str) {
    crate::surfaces::ensure_loaded(app);
    let mine: Vec<String> = assignments(d, port).iter().map(|a| a.to_line()).collect();
    let a = &mut app.hub.surf.assign;
    a.list.retain(|x| !(x.zone == d.model && mine.contains(&x.to_line())));
    if !a.list.iter().any(|x| x.zone == d.model) {
        a.zones.retain(|z| z.0 != d.model);
    }
    if !d.stop.is_empty() {
        app.hub.outs.send(port, d.stop);
    }
    crate::surfaces::touched(app);
}

/// The devices identified so far: (profile, Auto on, its port when online).
pub fn rows(app: &App) -> Vec<(&'static Profile, bool, Option<String>)> {
    PROFILES.iter().filter_map(|d| {
        let v = app.logic_settings.0.get(&key_of(d))?;
        let port = app.live.all_ports.iter().find(|p| profile_of(p).is_some_and(|x| std::ptr::eq(x, d))).cloned();
        Some((d, v == "1", port))
    }).collect()
}

/// The Auto checkbox clicked in the MIDI Controllers pane.
pub fn set_auto(app: &mut App, d: &'static Profile, on: bool) {
    app.logic_settings.0.insert(key_of(d), if on { "1" } else { "0" }.into());
    app.logic_settings.save();
    let port = app.live.all_ports.iter().find(|p| profile_of(p).is_some_and(|x| std::ptr::eq(x, d))).cloned();
    if let Some(port) = port {
        if on { auto_on(app, d, &port) } else { auto_off(app, d, &port) }
    }
}

#[derive(Default)]
struct State {
    seen: BTreeSet<String>,
    pending: Option<String>,
    applied: bool,
    was_bypassed: bool,
}

thread_local! {
    static STATE: std::cell::RefCell<State> = std::cell::RefCell::new(State::default());
}

/// Reset All Warnings: every device entry goes; the dialog shows again for connected devices.
pub fn reset(app: &mut App) {
    app.logic_settings.0.retain(|k, _| !k.starts_with(KEY));
    app.logic_settings.save();
    STATE.with(|s| s.borrow_mut().seen.clear());
}

/// Each frame: a newly connected known controller brings the dialog; the Auto choices are
/// applied at launch and when Bypass All Control Surfaces is turned off.
pub fn frame(app: &mut App, ctx: &egui::Context) {
    let bypass = app.hub.surf.bypass;
    let ports = app.live.all_ports.clone();
    let (apply, ask) = STATE.with(|s| {
        let mut s = s.borrow_mut();
        let apply = (!s.applied || (s.was_bypassed && !bypass)) && !bypass;
        s.applied = true;
        s.was_bypassed = bypass;
        for p in &ports {
            if s.seen.insert(p.clone()) && s.pending.is_none() {
                if let Some(d) = profile_of(p) {
                    if !app.logic_settings.0.contains_key(&key_of(d)) {
                        s.pending = Some(p.clone());
                    }
                }
            }
        }
        (apply, s.pending.clone())
    });
    if apply {
        for p in &ports {
            if let Some(d) = profile_of(p) {
                if app.logic_settings.0.get(&key_of(d)).is_some_and(|v| v == "1") {
                    auto_on(app, d, p);
                }
            }
        }
    }
    let Some(port) = ask else { return };
    let Some(d) = profile_of(&port) else {
        STATE.with(|s| s.borrow_mut().pending = None);
        return;
    };
    let mut answer = None;
    egui::Modal::new(egui::Id::unique("midictl-ask")).show(ctx, |ui| {
        ui.set_width(380.0);
        ui.label(egui::RichText::new(format!("A {} {} was found.", d.manufacturer, d.model)).strong());
        ui.add_space(4.0);
        ui.label("Do you want to use it as a control surface? Auto Assign maps its controls to Smart Controls and other functions; No uses it as a plain MIDI controller.");
        ui.add_space(8.0);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui.button("Auto Assign").clicked() {
                answer = Some(true);
            }
            if ui.button("No").clicked() {
                answer = Some(false);
            }
        });
    });
    if let Some(yes) = answer {
        STATE.with(|s| s.borrow_mut().pending = None);
        set_auto(app, d, yes);
    }
}

/// A Global "Smart Control" assignment: knob screen control n of the shown Smart Controls.
pub fn global(app: &mut App, param: &str, number: i32, v: i32, a: &Assignment) -> bool {
    if param != "Smart Control" {
        return false;
    }
    if let Some(view) = crate::smartcontrols::view(app) {
        let span = (a.max - a.min).max(1) as f32;
        crate::smartcontrols::move_control(app, view, (number - 1).max(0) as usize, ((v - a.min) as f32 / span).clamp(0.0, 1.0));
    }
    true
}

/// The Install window's rows for the profiled MIDI controllers: clicking one turns Auto on.
pub fn install_rows(app: &mut App, ui: &mut egui::Ui) {
    for d in PROFILES {
        if ui.selectable_label(false, format!("{} — {} (MIDI Controller)", d.manufacturer, d.model)).double_clicked() {
            set_auto(app, d, true);
        }
    }
}

/// The MIDI Controllers pane's table rows (Auto | Manufacturer | Model Name): the rows clicked.
pub fn table(app: &mut App, ui: &mut egui::Ui, p: &egui::Painter, head: egui::Rect, row_h: f32, id: egui::Id) -> usize {
    use egui::{pos2, vec2, Align2, Color32, Rect, Sense, Stroke};
    let rows = rows(app);
    let c = |x: u32| Color32::from_rgb((x >> 16) as u8, (x >> 8) as u8, x as u8);
    for (ri, (d, on, port)) in rows.iter().enumerate() {
        let rrw = Rect::from_min_size(pos2(head.min.x + 1.0, head.max.y + ri as f32 * row_h), vec2(head.width() - 2.0, row_h));
        // (offline devices: dimmed text)
        let tc = if port.is_some() { c(0xdfdfdf) } else { c(0x7a7978) };
        let b = Rect::from_min_size(pos2(rrw.min.x + 8.0, rrw.center().y - 8.0), vec2(16.0, 16.0));
        p.rect_filled(b, 3.5, if *on { c(0x397bf7) } else { c(0x424140) });
        if *on {
            p.line_segment([b.center() + vec2(-4.0, 0.0), b.center() + vec2(-1.2, 3.2)], Stroke::new(2.0, Color32::WHITE));
            p.line_segment([b.center() + vec2(-1.2, 3.2), b.center() + vec2(4.5, -3.8)], Stroke::new(2.0, Color32::WHITE));
        }
        let w = head.width() / 3.0;
        p.text(pos2(rrw.min.x + w + 8.0, rrw.center().y), Align2::LEFT_CENTER, d.manufacturer, crate::look::regular(13.0), tc);
        p.text(pos2(rrw.min.x + 2.0 * w + 8.0, rrw.center().y), Align2::LEFT_CENTER, d.model, crate::look::regular(13.0), tc);
        if ui.interact(b.expand(2.0), id.with(("midictl", ri)), Sense::click()).clicked() {
            set_auto(app, d, !on);
        }
    }
    rows.len()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn profiles_and_assignments() {
        let d = profile_of("nanoKONTROL2:nanoKONTROL2 _ CTRL 20:0").unwrap();
        assert_eq!(d.manufacturer, "KORG");
        let a = assignments(d, "nanoKONTROL2");
        // knobs: Smart Controls; faders (a device with knobs): the bank's volumes; buttons: key commands
        assert!(matches!(&a[0].class, Class::Global { param, number: 1 } if param == "Smart Control"));
        assert!(a.iter().any(|x| matches!(&x.class, Class::Strip { strip: Strip::FaderBank(0), param: StripParam::Volume })));
        assert!(a.iter().any(|x| matches!(&x.class, Class::KeyCommand(c) if c == "Go to Next Marker")));
        // one modeless zone named after the device
        assert!(a.iter().all(|x| x.zone == "nanoKONTROL2" && x.mode.is_empty()));
        // a fader-only device: the faders take the knob screen controls
        let f = profile_of("Pocket Fader MIDI 1").unwrap();
        assert!(matches!(&assignments(f, "p")[2].class, Class::Global { number: 3, .. }));
        // a single fader labelled Volume: the selected strip
        let k = profile_of("Keystation 49 MK3").unwrap();
        assert!(matches!(&assignments(k, "p")[0].class, Class::Strip { strip: Strip::Selected, param: StripParam::Volume }));
        assert!(profile_of("Some Synth").is_none());
    }

    #[test]
    fn auto_keeps_user_assignments() {
        let ctx = egui::Context::default();
        let mut app = App::new(&eframe::CreationContext::_new_kittest(ctx), None);
        // (hermetic: none of the user's own surfaces or assignments from ~/.config)
        app.hub.surf.loaded = true;
        app.hub.surf.devices.clear();
        app.hub.surf.assign.list.clear();
        app.hub.surf.assign.zones.clear();
        let d = profile_of("MPK mini 3").unwrap();
        let mut mine = Assignment::learned("MPK mini 3", cs::parse_msg("B0 46 Lo7"), Class::Strip { strip: Strip::Selected, param: StripParam::Pan });
        mine.zone = "User".into();
        app.hub.surf.assign.list.push(mine);
        auto_on(&mut app, d, "MPK mini 3");
        // (K1 kept the user's assignment; K2..K8 are new)
        assert_eq!(app.hub.surf.assign.list.len(), 8);
        assert!(app.hub.surf.assign.zones.iter().any(|z| z.0 == "MPK mini 3" && z.1.is_empty()));
        // a changed one stays when Auto turns off
        let k = app.hub.surf.assign.list.iter().position(|x| x.control_name == "K2").unwrap();
        app.hub.surf.assign.list[k].multiply = 2.0;
        auto_off(&mut app, d, "MPK mini 3");
        assert_eq!(app.hub.surf.assign.list.len(), 2);
    }
}
