//! OSC control surfaces, as Logic's Controller Assignments OSC tab and OSC devices work: an OSC
//! device in the Control Surfaces Setup window has Host Name, Output Port and Input Port fields
//! (UDP over IPv4 only); each assignment's OSC tab holds the paths it uses: Value (the message
//! that sends the parameter value, a normalized float 0.0–1.0; global and control surface group
//! parameters go non-normalized, e.g. a fader bank as 0.0, 1.0, 2.0), Touch/Release (1.0
//! touched, 0.0 released), Label (the parameter name) and Value String (the current value as
//! text). Incoming messages on a Value path run the assignment; values go back out as feedback.

use crate::app::App;
use lg_core::ctrlsurf::{Assignment, Class, StripParam};
use lg_core::osc::{self, Arg};
use std::collections::BTreeMap;
use std::net::{Ipv4Addr, SocketAddrV4, UdpSocket};

pub const COMMANDS: &[&str] = &[];

pub const HOST: &str = "Control Surfaces / OSC / Host Name";
pub const OUT_PORT: &str = "Control Surfaces / OSC / Output Port";
pub const IN_PORT: &str = "Control Surfaces / OSC / Input Port";

/// The OSC tab's fields.
pub const FIELDS: [&str; 4] = ["Value", "Touch/Release", "Label", "Value String"];

#[derive(Default)]
struct State {
    sock: Option<(u16, UdpSocket)>,
    sent: BTreeMap<(usize, usize), Vec<u8>>,
    /// Assignments touched over OSC (Touch/Release 1.0).
    touched: BTreeMap<usize, bool>,
}

thread_local! {
    static STATE: std::cell::RefCell<State> = std::cell::RefCell::new(State::default());
}

/// Global and control surface group parameters go non-normalized.
pub fn normalized(a: &Assignment) -> bool {
    !matches!(a.class, Class::Global { .. } | Class::Group { .. })
}

fn range(a: &Assignment) -> (i32, i32) {
    match &a.class {
        Class::Group { param } => crate::surfext::gx_range(param),
        _ => (a.min, a.max),
    }
}

/// The OSC device's address (IPv4 only: a host name resolves to its IPv4 address).
fn target(app: &App) -> Option<std::net::SocketAddr> {
    use std::net::ToSocketAddrs;
    let host = app.logic_settings.get(HOST);
    let port: u16 = app.logic_settings.get(OUT_PORT).parse().ok()?;
    if host.is_empty() || port == 0 {
        return None;
    }
    (host.as_str(), port).to_socket_addrs().ok()?.find(|a| a.is_ipv4())
}

/// The text of an assignment's current value (Value String).
pub fn value_string(app: &App, a: &Assignment, v01: f32) -> String {
    if let Class::Strip { strip, param: StripParam::Volume } = &a.class {
        if let Some(db) = crate::surfaces::strip_db(app, strip) {
            return if db <= -95.0 { "-∞ dB".into() } else { format!("{db:.1} dB") };
        }
    }
    if normalized(a) {
        format!("{:.0}", v01 * 100.0)
    } else {
        let (lo, hi) = range(a);
        format!("{}", osc::feedback_value(v01, false, lo, hi))
    }
}

/// An incoming OSC message: the assignments whose Value or Touch/Release path it is.
pub fn input(app: &mut App, ctx: &egui::Context, path: &str, args: &[Arg]) -> bool {
    let x = args.first().and_then(|a| a.as_f32()).unwrap_or(1.0);
    let mut took = false;
    for i in 0..app.hub.surf.assign.list.len() {
        if !app.hub.surf.assign.is_active(i) {
            continue;
        }
        let a = app.hub.surf.assign.list[i].clone();
        if !a.osc[0].is_empty() && a.osc[0] == path {
            let (lo, hi) = range(&a);
            let v = if normalized(&a) { osc::to_value(x, true, a.min, a.max) } else { osc::to_value(x, false, lo, hi) };
            crate::surfaces::run(app, ctx, &a, v);
            took = true;
        } else if !a.osc[1].is_empty() && a.osc[1] == path {
            STATE.with(|s| s.borrow_mut().touched.insert(i, x >= 0.5));
            took = true;
        }
    }
    took
}

/// Is an assignment held by an OSC touch?
pub fn touched(i: usize) -> bool {
    STATE.with(|s| s.borrow().touched.get(&i).copied().unwrap_or(false))
}

/// Each frame: reads the input port, sends Value / Label / Value String feedback.
pub fn frame(app: &mut App, ctx: &egui::Context) {
    let in_port: u16 = app.logic_settings.get(IN_PORT).parse().unwrap_or(0);
    let mut msgs = Vec::new();
    STATE.with(|s| {
        let mut s = s.borrow_mut();
        if in_port == 0 {
            s.sock = None;
            return;
        }
        if s.sock.as_ref().map(|x| x.0) != Some(in_port) {
            s.sock = UdpSocket::bind(SocketAddrV4::new(Ipv4Addr::UNSPECIFIED, in_port)).ok().and_then(|u| u.set_nonblocking(true).ok().map(|_| (in_port, u)));
        }
        if let Some((_, u)) = &s.sock {
            let mut buf = [0u8; 2048];
            while let Ok(n) = u.recv(&mut buf) {
                if let Some(m) = osc::decode(&buf[..n]) {
                    msgs.push(m);
                }
            }
        }
    });
    if in_port == 0 {
        return;
    }
    for (path, args) in msgs {
        input(app, ctx, &path, &args);
    }
    let Some(to) = target(app) else { return };
    let mut out = Vec::new();
    for i in 0..app.hub.surf.assign.list.len() {
        let a = &app.hub.surf.assign.list[i];
        if a.osc[0].is_empty() && a.osc[2].is_empty() && a.osc[3].is_empty() || !app.hub.surf.assign.is_active(i) || touched(i) {
            continue;
        }
        let Some(v) = crate::surfext::value01(app, a) else { continue };
        let (lo, hi) = range(a);
        if !a.osc[0].is_empty() {
            out.push(((i, 0), osc::encode(&a.osc[0], &[Arg::Float(osc::feedback_value(v, normalized(a), lo, hi))])));
        }
        if !a.osc[2].is_empty() {
            out.push(((i, 2), osc::encode(&a.osc[2], &[Arg::Str(a.short_param())])));
        }
        if !a.osc[3].is_empty() {
            out.push(((i, 3), osc::encode(&a.osc[3], &[Arg::Str(value_string(app, a, v))])));
        }
    }
    STATE.with(|s| {
        let mut s = s.borrow_mut();
        let sock = s.sock.as_ref().and_then(|x| x.1.try_clone().ok());
        for (k, m) in out {
            if s.sent.get(&k) != Some(&m) {
                if let Some(u) = &sock {
                    let _ = u.send_to(&m, to);
                }
                s.sent.insert(k, m);
            }
        }
    });
}

/// The Expert view's OSC tab: the assignment's four paths.
pub fn tab(ui: &mut egui::Ui, a: &mut Assignment) {
    egui::Grid::new("cs-osc").num_columns(2).spacing(egui::vec2(8.0, 4.0)).show(ui, |ui| {
        for (k, f) in FIELDS.iter().enumerate() {
            ui.label(format!("{f}:"));
            ui.add(egui::TextEdit::singleline(&mut a.osc[k]).font(egui::TextStyle::Monospace).hint_text("/path"));
            ui.end_row();
        }
    });
}

/// The OSC device's fields in the Control Surfaces Setup window.
pub fn device_fields(app: &mut App, ui: &mut egui::Ui) {
    ui.strong("OSC Device");
    egui::Grid::new("cs-osc-dev").num_columns(2).spacing(egui::vec2(8.0, 4.0)).show(ui, |ui| {
        for (key, label) in [(HOST, "Host Name:"), (OUT_PORT, "Output Port:"), (IN_PORT, "Input Port:")] {
            ui.label(label);
            let mut t = app.logic_settings.get(key);
            if ui.add(egui::TextEdit::singleline(&mut t).desired_width(140.0)).changed() {
                app.logic_settings.0.insert(key.to_string(), t);
                app.logic_settings.save();
            }
            ui.end_row();
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use lg_core::ctrlsurf::{parse_msg, Strip};

    #[test]
    fn osc_paths_round_trip_and_run() {
        let mut a = Assignment::learned("", parse_msg("B0 07 Lo7"), Class::Strip { strip: Strip::Selected, param: StripParam::Pan });
        a.osc = ["/pan".into(), "/pan/touch".into(), "/pan/label".into(), String::new()];
        let back = Assignment::from_line(&a.to_line()).unwrap();
        assert_eq!(back.osc, a.osc);
        assert!(normalized(&a));
        assert!(!normalized(&Assignment::learned("", vec![], Class::Group { param: "Fader Bank for Current View".into() })));
        let ctx = egui::Context::default();
        let mut app = App::new(&eframe::CreationContext::_new_kittest(ctx.clone()), None);
        app.set_project(crate::demo::song(), true);
        app.selected_track = Some(0);
        app.logic_settings.0.insert(crate::surfpref::PICKUP.to_string(), "0".into());
        app.hub.surf.assign.list.push(a);
        assert!(input(&mut app, &ctx, "/pan", &[Arg::Float(0.0)]));
        assert!((app.project.as_ref().unwrap().tracks[0].pan + 1.0).abs() < 0.02);
        // touch: 1.0 touched, 0.0 released
        input(&mut app, &ctx, "/pan/touch", &[Arg::Float(1.0)]);
        assert!(touched(0));
        input(&mut app, &ctx, "/pan/touch", &[Arg::Float(0.0)]);
        assert!(!touched(0));
        assert!(!input(&mut app, &ctx, "/other", &[]));
    }
}
