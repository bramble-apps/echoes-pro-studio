//! Multi-output instruments (Logic's "Using multi-output instruments"): an instrument slot can hold
//! the Multi Output instance of an instrument that offers one (Sampler: 16 stereo outputs;
//! Ultrabeat: 8 stereo + 8 mono). Outputs 1-2 stay on the instrument's own channel strip; every
//! further output is reached through an aux channel strip, which the + button on the
//! instrument's strip in the Mixer adds (to its right, one per output, up to what the instrument
//! has) and the − button removes again. Sounds / zones / groups routed to an output other than
//! Main leave the main strip and play on that output's aux.
//!
//! Model: the tracks with a Multi Output instance (by track id) and the links aux bus → (track,
//! output). An aux made by + reads a bus of its own; the engine writes the instrument's output
//! straight into that bus, before the instrument strip's inserts and fader (as Logic's
//! instrument outputs feed their auxes). A link counts only while an aux still reads its bus, so
//! Undo / Delete Channel Strips of the aux simply end it. Saved in the project's sidecar.

use crate::app::App;
use crate::audio::Engine;
use egui::{Color32, Rect, Sense};
use std::collections::HashSet;

pub const COMMANDS: &[&str] = &[];

/// One aux strip fed by an instrument output: the aux's input bus, the track (id) and the
/// output (0 = 3-4, the first after Main).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Link {
    pub bus: usize,
    pub track: u64,
    pub out: usize,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct State {
    /// Tracks whose instrument slot holds the Multi Output instance.
    pub on: HashSet<u64>,
    pub links: Vec<Link>,
}

/// The instrument's outputs after Main (1-2), when it has a Multi Output instance.
pub fn outputs_for(name: &str) -> Vec<String> {
    match name {
        "Sampler" | "EXS24" => (1..16).map(|k| format!("{}-{}", 2 * k + 1, 2 * k + 2)).collect(),
        "Ultrabeat" => lg_synth::ultrabeat::OUTPUTS[1..].iter().map(|s| s.to_string()).collect(),
        "Drum Kit Designer" => lg_synth::drums::MULTI_OUTPUTS[1..].iter().map(|s| s.to_string()).collect(),
        _ => Vec::new(),
    }
}

/// The Instrument slot submenu label of the multi-output instance (None: the instrument has none).
pub fn instance_label(name: &str) -> Option<&'static str> {
    match name {
        "Sampler" => Some("Multi Output (16xStereo)"),
        "Ultrabeat" => Some("Multi Output (8xStereo, 8xMono)"),
        "Drum Kit Designer" => Some("Multi Output"),
        _ => None,
    }
}

/// The Multi Output entry in an instrument's slot submenu (beside Stereo); true when chosen.
pub fn menu_item(ui: &mut egui::Ui, name: &str) -> bool {
    let Some(label) = instance_label(name) else { return false };
    if ui.button(label).clicked() {
        ui.close();
        return true;
    }
    false
}

fn track_id(app: &App, t: usize) -> Option<u64> {
    app.project.as_ref()?.tracks.get(t).map(|tr| tr.extra.id)
}

fn track_of(app: &App, id: u64) -> Option<usize> {
    app.project.as_ref()?.tracks.iter().position(|tr| tr.extra.id == id)
}

/// The track's instrument (the slot's choice, else the project's plug-in in the instrument slot).
pub fn inst_name(app: &App, t: usize) -> Option<String> {
    if let Some(n) = app.instrument_choice.get(&t) {
        return (!n.is_empty()).then(|| n.clone());
    }
    app.project.as_ref()?.tracks.get(t)?.plugins.iter().find(|u| u.slot == 2).map(|u| u.name.clone())
}

/// The track's strip is a multi-output instrument strip (its outputs after Main, else empty).
pub fn track_outputs(app: &App, t: usize) -> Vec<String> {
    match (track_id(app, t), inst_name(app, t)) {
        (Some(id), Some(n)) if app.tm.mx.multi.on.contains(&id) => outputs_for(&n),
        _ => Vec::new(),
    }
}

/// Instrument slot ▸ Stereo or Multi Output chosen for track `t`.
pub fn set_instance(app: &mut App, t: usize, multi: bool) {
    let Some(id) = track_id(app, t) else { return };
    let st = &mut app.tm.mx.multi;
    if multi {
        st.on.insert(id);
    } else if st.on.remove(&id) {
        // (the auxes stay, now without an input from this instrument)
        st.links.retain(|l| l.track != id);
    }
}

/// The track's live links (an aux still reads the bus), in output order.
pub fn links_of(app: &App, t: usize) -> Vec<Link> {
    let Some(id) = track_id(app, t) else { return Vec::new() };
    let mut v: Vec<Link> = app.tm.mx.multi.links.iter().copied().filter(|l| l.track == id && app.auxes.iter().any(|a| a.bus == l.bus)).collect();
    v.sort_by_key(|l| l.out);
    v
}

/// The aux index reading a link's bus.
fn aux_of(app: &App, l: &Link) -> Option<usize> {
    app.auxes.iter().position(|a| a.bus == l.bus)
}

/// An output's name: the Sampler's output label when one is set, else "3-4" etc.
fn output_label(app: &App, t: usize, out: usize) -> String {
    let outs = track_outputs(app, t);
    let plain = outs.get(out).cloned().unwrap_or_else(|| format!("{}", out + 3));
    if let Some(id) = track_id(app, t)
        && let Some(doc) = app.inst.docs.get(&id)
        && let Some(s) = doc.output_labels.get(&((out + 1) as u8))
        && !s.is_empty()
    {
        return s.clone();
    }
    plain
}

/// The + button: an aux for the next output not yet reached (None: all outputs have one).
pub fn add_aux(app: &mut App, t: usize) -> Option<usize> {
    let outs = track_outputs(app, t);
    let id = track_id(app, t)?;
    let used: Vec<usize> = links_of(app, t).iter().map(|l| l.out).collect();
    let out = (0..outs.len()).find(|o| !used.contains(o))?;
    crate::mixstate::checkpoint(app, "Add Aux Channel Strip");
    let a = crate::mixstate::new_aux(app, None);
    let bus = app.auxes[a].bus;
    app.auxes[a].name = output_label(app, t, out);
    let st = &mut app.tm.mx.multi;
    st.links.retain(|l| l.bus != bus);
    st.links.push(Link { bus, track: id, out });
    app.load_engine();
    Some(a)
}

/// The − button: the instrument's last output aux removed.
pub fn remove_aux(app: &mut App, t: usize) -> bool {
    let Some(l) = links_of(app, t).last().copied() else { return false };
    let Some(a) = aux_of(app, &l) else { return false };
    let removed = crate::mixstate::delete_strips(app, &[crate::mixer::AUX + a]) > 0;
    app.tm.mx.multi.links.retain(|x| *x != l);
    app.load_engine();
    removed
}

/// An aux's input slot label when an instrument output feeds it ("Sampler 3-4").
pub fn aux_input_label(app: &App, a: usize) -> Option<String> {
    let bus = app.auxes.get(a)?.bus;
    let l = app.tm.mx.multi.links.iter().find(|l| l.bus == bus)?;
    let t = track_of(app, l.track)?;
    let name = inst_name(app, t)?;
    let shown = lg_fx::shown(&name);
    let outs = track_outputs(app, t);
    Some(format!("{shown} {}", outs.get(l.out).map_or("", |s| s.as_str())))
}

/// The Mixer's strips: an instrument's output auxes right of its strip (shown with it).
pub fn order_strips(app: &App, strips: &mut Vec<usize>) {
    let aux = crate::mixer::AUX;
    let linked: Vec<(usize, Vec<usize>)> = strips
        .iter()
        .filter(|s| **s < aux)
        .map(|&t| (t, links_of(app, t).iter().filter_map(|l| aux_of(app, l)).map(|a| aux + a).collect::<Vec<_>>()))
        .filter(|(_, v)| !v.is_empty())
        .collect();
    if linked.is_empty() {
        return;
    }
    let all: HashSet<usize> = linked.iter().flat_map(|(_, v)| v.iter().copied()).collect();
    strips.retain(|s| !all.contains(s));
    for (t, v) in linked.into_iter().rev() {
        if let Some(p) = strips.iter().position(|s| *s == t) {
            for (k, s) in v.into_iter().enumerate() {
                strips.insert(p + 1 + k, s);
            }
        }
    }
}

/// The + / − buttons on a multi-output instrument strip (above the Mute / Solo pair).
pub fn strip_buttons(app: &mut App, ui: &mut egui::Ui, p: &egui::Painter, r: Rect, by: f32, s: usize) {
    if s >= crate::mixer::AUX {
        return;
    }
    let outs = track_outputs(app, s);
    if outs.is_empty() {
        return;
    }
    let n = links_of(app, s).len();
    let size = egui::vec2(16.0, 14.0);
    let y = by - size.y - 4.0;
    let add = Rect::from_min_size(egui::pos2(r.min.x + 6.0, y), size);
    let del = Rect::from_min_size(egui::pos2(add.max.x + 2.0, y), size);
    let id = ui.scope_id().with(("multiout", s));
    let draw = |p: &egui::Painter, rr: Rect, hov: bool, icon: &str, on: bool| {
        p.rect_filled(rr, 3.0, if hov { crate::look::button_on() } else { crate::look::group_bg() });
        let c = if on { crate::look::text() } else { Color32::from_gray(110) };
        crate::glyphs::paint(p, rr.shrink(2.0), icon, 10.0, c);
    };
    let ra = ui.interact(add, id.with("add"), Sense::click()).on_hover_text("Add an aux channel strip for the next output");
    draw(p, add, ra.hovered(), crate::glyphs::ph::PLUS, n < outs.len());
    if ra.clicked() && n < outs.len() {
        add_aux(app, s);
    }
    // (− only once an output aux exists)
    if n > 0 {
        let rd = ui.interact(del, id.with("del"), Sense::click()).on_hover_text("Delete the last output's aux channel strip");
        draw(p, del, rd.hovered(), crate::glyphs::ph::MINUS, true);
        if rd.clicked() {
            remove_aux(app, s);
        }
    }
}

/// Into the engine: which tracks run their Multi Output instance and which output feeds which bus.
pub fn to_engine(app: &App, e: &mut Engine) {
    let n = app.project.as_ref().map_or(0, |p| p.tracks.len());
    e.multi = (0..n)
        .map(|t| {
            let on = !track_outputs(app, t).is_empty();
            (on, if on { links_of(app, t).iter().map(|l| (l.out, l.bus)).collect() } else { Vec::new() })
        })
        .collect();
}

/// The sidecar lines: `multiout\t<track id>\t<bus>:<out>,…` for every multi-output track.
pub fn sidecar_lines(app: &App) -> String {
    let st = &app.tm.mx.multi;
    let mut ids: Vec<&u64> = st.on.iter().collect();
    ids.sort();
    let mut out = String::new();
    for id in ids {
        let links: Vec<String> = st.links.iter().filter(|l| l.track == *id).map(|l| format!("{}:{}", l.bus, l.out)).collect();
        out += &format!("multiout\t{id}\t{}\n", links.join(","));
    }
    out
}

pub fn apply_sidecar_line(app: &mut App, a: &str, b: &str) {
    let Ok(id) = a.parse::<u64>() else { return };
    let st = &mut app.tm.mx.multi;
    st.on.insert(id);
    for w in b.split(',') {
        if let Some((bus, out)) = w.split_once(':')
            && let (Ok(bus), Ok(out)) = (bus.parse(), out.parse())
        {
            st.links.push(Link { bus, track: id, out });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_multi_output_instruments_have_the_instance() {
        assert_eq!(outputs_for("Sampler").len(), 15);
        assert_eq!(outputs_for("Sampler")[0], "3-4");
        assert_eq!(outputs_for("Ultrabeat").len(), 15, "7 more stereo pairs and 8 mono outputs");
        assert!(outputs_for("Retro Synth").is_empty());
        assert!(instance_label("ES2").is_none());
        assert!(instance_label("Sampler").is_some());
    }

    #[test]
    fn sidecar_round_trip() {
        let mut app = crate::tm::test_app();
        app.tm.mx.multi = State::default();
        app.tm.mx.multi.on.insert(7);
        app.tm.mx.multi.links.push(Link { bus: 12, track: 7, out: 0 });
        app.tm.mx.multi.links.push(Link { bus: 13, track: 7, out: 2 });
        let lines = sidecar_lines(&app);
        let mut b = crate::tm::test_app();
        b.tm.mx.multi = State::default();
        for l in lines.lines() {
            let mut f = l.split('\t');
            assert_eq!(f.next(), Some("multiout"));
            apply_sidecar_line(&mut b, f.next().unwrap(), f.next().unwrap_or(""));
        }
        assert_eq!(b.tm.mx.multi, app.tm.mx.multi);
    }

    #[test]
    fn plus_adds_auxes_up_to_the_outputs_and_minus_removes_them() {
        let mut app = crate::tm::test_app();
        app.instrument_choice.insert(0, "Ultrabeat".into());
        assert!(track_outputs(&app, 0).is_empty(), "the stereo instance has no + button");
        set_instance(&mut app, 0, true);
        assert_eq!(track_outputs(&app, 0).len(), 15);
        let auxes = app.auxes.len();
        let a = add_aux(&mut app, 0).unwrap();
        add_aux(&mut app, 0).unwrap();
        assert_eq!(app.auxes.len(), auxes + 2);
        assert_eq!(app.auxes[a].name, "3-4");
        assert_eq!(aux_input_label(&app, a).as_deref(), Some(&*format!("{} 3-4", lg_fx::shown("Ultrabeat"))));
        let ls = links_of(&app, 0);
        assert_eq!(ls.iter().map(|l| l.out).collect::<Vec<_>>(), vec![0, 1]);
        // the auxes sit right of their instrument strip
        let mut strips = vec![0, 1, crate::mixer::AUX + a, crate::mixer::AUX + a + 1];
        order_strips(&app, &mut strips);
        assert_eq!(strips, vec![0, crate::mixer::AUX + a, crate::mixer::AUX + a + 1, 1]);
        // the engine gets each output's bus
        let mut e = crate::audio::Engine::new();
        to_engine(&app, &mut e);
        assert_eq!(e.multi[0], (true, vec![(0, ls[0].bus), (1, ls[1].bus)]));
        assert!(remove_aux(&mut app, 0));
        assert_eq!(links_of(&app, 0).len(), 1);
        assert_eq!(app.auxes.len(), auxes + 1);
        // back to Stereo: no outputs, the links gone
        set_instance(&mut app, 0, false);
        assert!(links_of(&app, 0).is_empty());
        to_engine(&app, &mut e);
        assert!(!e.multi[0].0);
    }
}
