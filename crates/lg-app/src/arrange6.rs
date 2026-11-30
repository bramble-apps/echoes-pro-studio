//! Arrange round 6: small Tracks-area facts.
//! - Autopunch button shortcut menu: Marquee Selection Engages Autopunch Recording (on by default)
//!   and Marquee Line Engages Autopunch Recording. Starting a recording with a marquee selection
//!   turns Autopunch on with the marquee as punch locators; a marquee line (a Marquee tool click
//!   on a lane) punches in there, the area running to the project end. With both options on, the
//!   marquee's tracks are record-enabled and all others record-disabled.
//! - ← / → move the marquee's end, Shift-← / → its start, by the division.
//! - Functions ▸ MIDI Region Parameters ▸ Apply All except Channel (and Delay).
//! - The control bar's autopunch locator fields: drag vertically.
//! - Snap ▸ Alignment Guides.

#[allow(unused_imports)]
use crate::menuscroll::{PopupFit as _, ResponseFit as _, UiFit as _};
use crate::app::App;
use egui::{pos2, Color32, Rect, Sense, Stroke};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

pub const COMMANDS: &[&str] = &[
    "Apply All except Channel",
    "Apply All except Channel and Delay",
    "Apply Region/Cell Parameters except Channel Permanently",
    "Apply Region/Cell Parameters except Channel and Delay Permanently",
    "Alignment Guides",
];

static SEL_ENGAGES: AtomicBool = AtomicBool::new(true);
static LINE_ENGAGES: AtomicBool = AtomicBool::new(false);
thread_local! {
    /// The marquee line: (tick, track).
    static LINE: std::cell::Cell<Option<(u32, usize)>> = const { std::cell::Cell::new(None) };
}

pub fn set_line(at: Option<(u32, usize)>) {
    LINE.with(|c| c.set(at));
}

pub fn line() -> Option<(u32, usize)> {
    LINE.with(|c| c.get())
}

/// The marquee line, drawn on its lane (`lane`: the row's top and height on screen).
pub fn draw_line(p: &egui::Painter, x: f32, lane: (f32, f32)) {
    p.line_segment([pos2(x, lane.0 + 1.0), pos2(x, lane.0 + lane.1 - 1.0)], Stroke::new(1.5, Color32::from_white_alpha(220)));
}

/// The Autopunch button's shortcut menu.
pub fn autopunch_menu(resp: &egui::Response) {
    resp.context_menu_fit(|ui| {
        for (flag, name) in [(&SEL_ENGAGES, "Marquee Selection Engages Autopunch Recording"), (&LINE_ENGAGES, "Marquee Line Engages Autopunch Recording")] {
            let on = flag.load(Relaxed);
            if ui.button(if on { format!("✓ {name}") } else { name.to_string() }).clicked() {
                flag.store(!on, Relaxed);
                ui.close();
            }
        }
    });
}

pub fn with_menu(resp: egui::Response) -> egui::Response {
    autopunch_menu(&resp);
    resp
}

/// Before a recording starts: the marquee (or the marquee line) becomes the autopunch area.
pub fn engage(app: &mut App) {
    let (sel, ln) = (SEL_ENGAGES.load(Relaxed), LINE_ENGAGES.load(Relaxed));
    let marquee = app.ta.regions.marquee.clone().filter(|m| m.to > m.from);
    if let (true, Some(m)) = (sel, marquee) {
        crate::recording::set_punch(app, (m.from, m.to));
        app.ta.regions.marquee = None;
        if ln {
            app.armed = m.tracks.iter().copied().collect();
        }
    } else if let (true, Some((tick, t))) = (ln, line()) {
        let end = crate::nav::project_end(app).max(tick + app.bar_ticks());
        crate::recording::set_punch(app, (tick, end));
        set_line(None);
        if sel {
            app.armed = [t].into_iter().collect();
        }
    }
}

/// ← / → : the marquee's end; Shift-← / → : its start (by the division). False without a marquee.
pub fn marquee_arrow(app: &mut App, name: &str) -> bool {
    let step = app.division_ticks().max(1);
    let Some(m) = app.ta.regions.marquee.clone() else { return false };
    let next = name.contains("Next");
    // (as Logic's: to the next / previous audio transient, region border or MIDI event start or
    // end in the marquee's tracks; where there is none, by the division)
    let marks = marquee_transients(app, &m.tracks);
    let moved = |v: u32| transient_step(&marks, v, next).unwrap_or(if next { v + step } else { v.saturating_sub(step) });
    let Some(m) = app.ta.regions.marquee.as_mut() else { return false };
    if name.starts_with("Toggle") {
        let to = moved(m.from);
        if to < m.to {
            m.from = to;
        }
    } else {
        let to = moved(m.to);
        if to > m.from {
            m.to = to;
        }
    }
    true
}

/// The nearest mark after (`next`) or before `v`.
pub fn transient_step(marks: &[u32], v: u32, next: bool) -> Option<u32> {
    if next {
        marks.iter().copied().filter(|&x| x > v).min()
    } else {
        marks.iter().copied().filter(|&x| x < v).max()
    }
}

/// Where the marquee's edges snap when shifted (project ticks): the borders of the regions on
/// `tracks`, their MIDI note starts and ends and their audio transients.
fn marquee_transients(app: &App, tracks: &[usize]) -> Vec<u32> {
    let Some(p) = app.project.as_ref() else { return Vec::new() };
    let mut out = Vec::new();
    for &t in tracks {
        let Some(tr) = p.tracks.get(t) else { continue };
        for (ri, rg) in tr.regions.iter().enumerate() {
            // region borders and MIDI event starts and ends
            out.push(rg.start);
            out.push(rg.start + rg.length);
            // (notes are at song positions)
            for n in &rg.notes {
                out.push(n.pos);
                out.push(n.pos + n.len);
            }
            let Some(a) = &rg.audio else { continue };
            let Some(l) = crate::audioedit::loaded_ref(app, &a.file) else { continue };
            let Some(trs) = &l.transients else { continue };
            let x = crate::audioedit::extras(app, t, ri);
            let rate = l.audio.rate as f64;
            let s0 = app.seconds_at(rg.start as f64);
            for &f in trs {
                if f < x.offset {
                    continue;
                }
                let tick = crate::smarttempo::tick_at(app, s0 + (f - x.offset) as f64 / rate).round();
                if tick >= rg.start as f64 && tick < (rg.start + rg.length) as f64 {
                    out.push(tick as u32);
                }
            }
        }
    }
    out
}

/// Apply All except Channel (and Delay): the region's playback parameters written into its notes;
/// stored MIDI channels stay as they are, and (and Delay) the Delay parameter stays a parameter.
pub fn apply_except(rg: &mut lg_core::Region, keep_delay: bool) {
    let props = rg.props;
    let mut applied = props;
    if keep_delay {
        applied.delay = 0;
    }
    let start = rg.start;
    rg.notes = rg.notes.iter().map(|n| lg_core::events::Note { channel: n.channel, ..applied.apply(n, start) }).collect();
    rg.props = lg_core::project::RegionProps { looped: props.looped, ..Default::default() };
    if keep_delay {
        rg.props.delay = props.delay;
        rg.props.delay_ms = props.delay_ms;
    }
}

pub fn command(app: &mut App, ctx: &egui::Context, name: &str) -> bool {
    match name {
        "Apply All except Channel" | "Apply Region/Cell Parameters except Channel Permanently" | "Apply All except Channel and Delay" | "Apply Region/Cell Parameters except Channel and Delay Permanently" => {
            let keep_delay = name.contains("Delay");
            let sel = app.region_selection();
            if sel.is_empty() {
                return true;
            }
            app.checkpoint(name);
            if let Some(p) = app.project.as_mut() {
                for (t, r) in sel {
                    if let Some(rg) = p.tracks.get_mut(t).and_then(|tr| tr.regions.get_mut(r)).filter(|rg| rg.audio.is_none()) {
                        apply_except(rg, keep_delay);
                    }
                }
            }
            app.after_edit();
        }
        "Alignment Guides" => app.command(ctx, "Toggle Alignment Guides"),
        _ => return false,
    }
    true
}

/// A control-bar autopunch locator field: dragging it vertically moves that punch locator by
/// beats (up: later).
pub fn punch_field(app: &mut App, ui: &mut egui::Ui, r: Rect, out: bool) {
    let resp = ui.interact(r, ui.id().with(("lcd-punch", out)), Sense::drag()).on_hover_cursor(egui::CursorIcon::ResizeVertical);
    if !resp.dragged() {
        return;
    }
    let id = resp.id.with("acc");
    let acc = ui.data(|d| d.get_temp::<f32>(id).unwrap_or(0.0)) - resp.drag_delta().y;
    let steps = (acc / 6.0).trunc();
    ui.data_mut(|d| d.insert_temp(id, acc - steps * 6.0));
    if steps != 0.0 {
        let beat = (app.bar_ticks() / app.project.as_ref().map_or(4, |p| p.signature.0.max(1) as u32)).max(1) as i64;
        app.rec.punch = punch_moved(app.rec.punch, out, steps as i64 * beat);
    }
}

/// A punch locator moved by `d` ticks, the area kept at least a tick long.
pub fn punch_moved((a, b): (u32, u32), out: bool, d: i64) -> (u32, u32) {
    if out {
        (a, (b as i64 + d).max(a as i64 + 1) as u32)
    } else {
        ((a as i64 + d).clamp(0, b as i64 - 1) as u32, b)
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn marquee_to_transients() {
        let marks = [100, 400, 900];
        assert_eq!(super::transient_step(&marks, 400, true), Some(900));
        assert_eq!(super::transient_step(&marks, 400, false), Some(100));
        assert_eq!(super::transient_step(&marks, 950, true), None);
    }

    use super::*;
    use crate::regionops::Marquee;

    fn app() -> App {
        let ctx = egui::Context::default();
        let mut a = App::new(&eframe::CreationContext::_new_kittest(ctx), None);
        a.set_project(crate::demo::song(), true);
        a
    }

    #[test]
    fn a_marquee_becomes_the_autopunch_area() {
        let mut a = app();
        SEL_ENGAGES.store(true, Relaxed);
        LINE_ENGAGES.store(true, Relaxed);
        a.autopunch = false;
        a.armed = [3].into_iter().collect();
        a.ta.regions.marquee = Some(Marquee { from: 3840, to: 2 * 3840, tracks: vec![0, 1] });
        engage(&mut a);
        assert!(a.autopunch && a.ta.regions.marquee.is_none());
        assert_eq!(a.rec.punch, (3840, 7680));
        let mut armed: Vec<usize> = a.armed.iter().copied().collect();
        armed.sort();
        assert_eq!(armed, vec![0, 1], "both options: only the marquee's tracks are record-enabled");
        // a marquee line: punch in there, out at the project end
        a.autopunch = false;
        set_line(Some((3840, 1)));
        engage(&mut a);
        assert!(a.autopunch && line().is_none());
        assert_eq!(a.rec.punch.0, 3840);
        assert!(a.rec.punch.1 >= crate::nav::project_end(&a).max(3840 + a.bar_ticks()));
        // neither option: nothing happens
        SEL_ENGAGES.store(false, Relaxed);
        LINE_ENGAGES.store(false, Relaxed);
        a.autopunch = false;
        a.ta.regions.marquee = Some(Marquee { from: 0, to: 3840, tracks: vec![0] });
        engage(&mut a);
        assert!(!a.autopunch && a.ta.regions.marquee.is_some());
        SEL_ENGAGES.store(true, Relaxed);
    }

    #[test]
    fn arrows_move_the_marquee_ends() {
        let mut a = app();
        assert!(!marquee_arrow(&mut a, "Select Next Region/Cell/Event or Move Marquee End (or Marquee Point) to Next Transient"));
        // (an empty track: by the division)
        a.project.as_mut().unwrap().tracks[0].regions.clear();
        a.ta.regions.marquee = Some(Marquee { from: 3840, to: 2 * 3840, tracks: vec![0] });
        let d = a.division_ticks();
        assert!(marquee_arrow(&mut a, "Select Next Region/Cell/Event or Move Marquee End (or Marquee Point) to Next Transient"));
        assert_eq!(a.ta.regions.marquee.as_ref().unwrap().to, 7680 + d);
        assert!(marquee_arrow(&mut a, "Toggle Previous Region/Cell/Event or Move Marquee Start (or Extend Marquee Selection) to Previous Transient"));
        assert_eq!(a.ta.regions.marquee.as_ref().unwrap().from, 3840 - d);
        // a region there: the end goes to its border
        let rg = lg_core::Region { name: "r".into(), start: 9000, length: 2000, notes: Vec::new(), audio: None, muted: false, source: None, origin: None, props: Default::default(), ext: Default::default() };
        a.project.as_mut().unwrap().tracks[0].regions.push(rg);
        assert!(marquee_arrow(&mut a, "Select Next Region/Cell/Event or Move Marquee End (or Marquee Point) to Next Transient"));
        assert_eq!(a.ta.regions.marquee.as_ref().unwrap().to, 9000);
    }

    #[test]
    fn apply_all_except_channel_and_delay() {
        let mut a = app();
        let (t, r) = {
            let p = a.project.as_ref().unwrap();
            p.tracks.iter().enumerate().find_map(|(t, tr)| tr.regions.iter().position(|r| r.audio.is_none() && !r.notes.is_empty()).map(|r| (t, r))).unwrap()
        };
        let rg = &mut a.project.as_mut().unwrap().tracks[t].regions[r];
        rg.props.transpose = 2;
        rg.props.delay = 30;
        rg.notes[0].channel = 5;
        let (p0, pos0) = (rg.notes[0].pitch, rg.notes[0].pos);
        let mut both = rg.clone();
        apply_except(&mut both, true);
        assert_eq!((both.notes[0].pitch, both.notes[0].pos, both.notes[0].channel), (p0 + 2, pos0, 5));
        assert_eq!((both.props.transpose, both.props.delay), (0, 30), "Delay stays a parameter");
        let mut ch = rg.clone();
        apply_except(&mut ch, false);
        assert_eq!((ch.notes[0].pitch, ch.notes[0].channel, ch.props.delay), (p0 + 2, 5, 0));
        assert_ne!(ch.notes[0].pos, pos0, "the delay is written into the notes");
    }

    #[test]
    fn punch_fields_move() {
        assert_eq!(punch_moved((960, 1920), false, 960), (1919, 1920));
        assert_eq!(punch_moved((960, 1920), false, -2000), (0, 1920));
        assert_eq!(punch_moved((960, 1920), true, -2000), (960, 961));
        assert_eq!(punch_moved((960, 1920), true, 480), (960, 2400));
    }
}
