//! Step Sequencer automation rows, as Logic has them: a row assigned to an automatable parameter
//! (a MIDI controller, pitch bend, channel pressure, a channel strip parameter, a Smart Controls
//! screen control or a plug-in parameter) whose steps write stepped automation into the pattern
//! region: its region automation, played over the track's own. Only steps that are turned on
//! change the value; Latch holds each value until a step with a different value plays, Slide
//! glides from one step's value to the next. Rows come from Add Row ▸ Automation, Row Assignment
//! ▸ Automation (which turns a note row into an automation row), or Learn: moving a control in
//! Studio or on a MIDI controller adds (Learn Add) or assigns (Learn Assign) a row. Live Record
//! and Step Record write moved values into the matching row (made if missing).
//!
//! Pattern regions are also kept with the project here (Studio's project settings file), so
//! their rows, steps and automation rows load again with the project.

use crate::app::App;
use crate::automation::{self, Key, MIDI_SLOT, SC_SLOT};
use crate::stepinsp::AutoMode;
use crate::stepseq::{is_auto_row, Mode, Row, Step, StepPattern};
use lg_core::project::AutoLane;
use std::sync::Mutex;
use std::time::{Duration, Instant};

pub const COMMANDS: &[&str] = &[
    "Clear Current Edit Mode Values for All Automation Rows",
    "Randomize Current Edit Mode Values for All Automation Rows",
    "Current Edit Mode for All Rows",
    "Current Edit Mode for Note Rows",
    "Current Edit Mode for Automation Rows",
];

// ---- rows ---------------------------------------------------------------------------------------

/// Sort By Type's order: notes, Melodic, MIDI CC, pitch bend, channel pressure, channel strip,
/// Smart Controls, plug-in parameters.
pub fn type_rank(r: &Row) -> u8 {
    match r.opts.target {
        None if crate::stepseq::is_melodic(r) => 1,
        None => 0,
        Some(k) => match k.plugin {
            Some((MIDI_SLOT, n)) if n == crate::autoext::PITCH_BEND => 3,
            Some((MIDI_SLOT, n)) if n == crate::autoext::AFTERTOUCH => 4,
            Some((MIDI_SLOT, _)) => 2,
            None => 5,
            Some((SC_SLOT, _)) => 6,
            Some(_) => 7,
        },
    }
}

/// A step's automation value (0–127) from its Velocity/Value (1–127).
pub fn value_of(s: &Step) -> u8 {
    ((s.velocity.clamp(1, 127) as u32 - 1) * 127 / 126) as u8
}

/// The Velocity/Value that gives automation value `v` (0–127).
pub fn velocity_for(v: f32) -> u8 {
    (1.0 + v.clamp(0.0, 127.0) * 126.0 / 127.0).round() as u8
}

/// A new automation row for `key`, its steps at the parameter's current value.
pub fn new_row(app: &App, t: usize, key: Key) -> Row {
    let mut r = Row::new(automation::key_name(app, t, key), 0);
    let vel = velocity_for(automation::current_value(app, t, key));
    r.steps.iter_mut().for_each(|s| s.velocity = vel);
    set_target(&mut r, key);
    r
}

fn set_target(r: &mut Row, key: Key) {
    r.opts.target = Some(key);
    r.degree = None;
    // (automation rows have Value, no note subrows)
    r.subs.retain(|m| row_modes(true).contains(m));
    if r.subs.is_empty() {
        r.subs = vec![Mode::Velocity];
    }
}

/// Row Assignment ▸ Automation: the row writes automation of `key` from now on (a note row
/// becomes an automation row; its steps stay).
pub fn assign(r: &mut Row, key: Key, name: String) {
    set_target(r, key);
    r.name = name;
}

/// Row Assignment ▸ Melodic or Chord Degrees: the row becomes that kind of row (its note,
/// degree, subrows and name), keeping its steps; an automation row becomes a note row.
pub fn assign_like(r: &mut Row, like: Row) {
    r.opts.target = None;
    r.pitch = like.pitch;
    r.degree = like.degree;
    r.subs = like.subs;
    r.sub = like.sub;
    r.name = like.name;
}

/// The edit modes a row offers: automation rows have Value in place of Velocity and none of the
/// note modes (Gate, Tie, Note, Octave, Note Repeat).
pub fn row_modes(auto: bool) -> Vec<Mode> {
    if auto {
        vec![Mode::OnOff, Mode::Velocity, Mode::Loop, Mode::Chance, Mode::Offset, Mode::Skip, Mode::Rate]
    } else {
        Mode::ALL.to_vec()
    }
}

/// An edit mode's name in a row header: Velocity on note rows, Value on automation rows.
pub fn mode_label(m: Mode, auto: bool) -> &'static str {
    match m {
        Mode::Velocity if auto => "Value",
        Mode::Velocity => "Velocity",
        m => m.name(),
    }
}

/// The value written in a step: an automation row's Value in its parameter's own units (dB,
/// pan, a plug-in's range), else the mode's.
pub fn step_text(app: &App, t: usize, row: &Row, mode: Mode, s: &Step) -> String {
    match row.opts.target {
        Some(k) if mode == Mode::Velocity => automation::key_label(app, t, k, value_of(s) as f32),
        _ => mode.text(s),
    }
}

/// The rows a Clear / Randomize command names: All Note Rows, All Automation Rows, else all.
pub fn rows_named(p: &StepPattern, name: &str) -> Vec<usize> {
    let want = if name.ends_with("Note Rows") {
        Some(false)
    } else if name.ends_with("Automation Rows") {
        Some(true)
    } else {
        None
    };
    (0..p.rows.len()).filter(|&k| want.is_none_or(|a| is_auto_row(&p.rows[k]) == a)).collect()
}

/// The Add Row and Row Assignment pop-ups' Automation submenu: the track's automation
/// parameters (Main, Smart Controls, the plug-ins by slot, MIDI).
pub fn param_menu(app: &mut App, ui: &mut egui::Ui, t: usize, cur: Option<Key>) -> Option<Key> {
    let mut chosen = None;
    automation::param_menu(app, ui, t, cur.unwrap_or(Key::channel(automation::VOLUME)), &mut |_, k| chosen = Some(k));
    chosen.map(Key::abs)
}

// ---- playback -----------------------------------------------------------------------------------

/// The automation rows as region automation (ticks from the region's start) over `len` ticks:
/// one lane per row, a point on each step that is turned on (and plays: Chance, Condition),
/// held (Latch) or gliding to the next (Slide).
pub fn render(p: &StepPattern, len: u32, seed: u64) -> Vec<AutoLane> {
    let any_solo = p.rows.iter().any(|r| r.solo);
    let mut out: Vec<AutoLane> = Vec::new();
    for (ri, row) in p.rows.iter().enumerate() {
        let Some(key) = row.opts.target else { continue };
        if row.mute || (any_solo && !row.solo) || len == 0 {
            continue;
        }
        let n = p.row_len(row);
        let rate = row.rate.unwrap_or(p.rate).max(1);
        let start = (row.start as usize).min(n.saturating_sub(1));
        let active: Vec<usize> = (start..n).filter(|&k| !row.steps[k].skip).collect();
        if active.is_empty() {
            continue;
        }
        let min_rate = active.iter().filter_map(|&k| row.steps[k].rate).min().unwrap_or(rate).min(rate).max(1);
        let slots = len.div_ceil(min_rate) as usize;
        let order = crate::stepseq::play_order(row.play.unwrap_or(p.play), active.len(), slots, seed, ri);
        let pass_len: u32 = active.iter().map(|&k| row.steps[k].rate.unwrap_or(rate)).sum::<u32>().max(1);
        let passes = len.div_ceil(pass_len) as usize;
        let mut points: Vec<(u32, u8)> = Vec::new();
        let mut t = 0u32;
        for (slot, &oi) in order.iter().enumerate() {
            if t >= len {
                break;
            }
            let s = row.steps[active[oi]];
            let step_len = s.rate.unwrap_or(rate).max(1);
            let pass = slot / active.len();
            if s.on && crate::stepseq::chance(seed, ri, slot as u32) < s.chance && crate::stepinsp::cond_plays(s.cond, s.iter, s.cycles, pass, passes) {
                let off = step_len as i64 * s.offset.clamp(-50, 50) as i64 / 100;
                let at = (t as i64 + off).clamp(0, len as i64 - 1) as u32;
                let v = value_of(&s);
                // (a value only where it changes)
                if points.last().is_none_or(|l| l.1 != v) {
                    points.push((at, v));
                }
            }
            t += step_len;
        }
        if points.is_empty() {
            continue;
        }
        let slide = row.opts.auto_mode.unwrap_or(p.opts.auto_mode) == AutoMode::Slide;
        let steps = if slide { Vec::new() } else { points.iter().map(|p| p.0).collect() };
        let lane = AutoLane { param: key.param, plugin: key.plugin, points, steps, ..Default::default() };
        // (two rows on one parameter: the lower row's points join the upper's)
        if let Some(l) = out.iter_mut().find(|l| Key::of(l) == key) {
            l.points.extend(lane.points);
            l.points.sort_by_key(|p| p.0);
            l.steps.extend(lane.steps);
        } else {
            out.push(lane);
        }
    }
    out
}

/// A pattern region's automation lanes after a change: the lanes the rows wrote last time
/// (`old`) and the ones they write now are replaced; lanes of other parameters stay.
pub fn replace_lanes(lanes: &mut Vec<AutoLane>, new: Vec<AutoLane>, old: &[Key]) {
    lanes.retain(|l| {
        let k = Key::of(l);
        !old.contains(&k) && !new.iter().any(|n| Key::of(n) == k)
    });
    lanes.extend(new);
}

// ---- Learn and recording --------------------------------------------------------------------------

/// Parameters moved since the Step Sequencer last looked: (track, None for a MIDI controller),
/// the parameter, its value 0–127, when.
static MOVED: Mutex<Vec<(Option<usize>, Key, f32, Instant)>> = Mutex::new(Vec::new());
static LAST: Mutex<Option<Instant>> = Mutex::new(None);

/// A parameter moved (a control in Studio on track `t`, or a MIDI controller: `t` None).
pub fn moved(t: Option<usize>, key: Key, value: f32) {
    if let Ok(mut m) = MOVED.lock() {
        let now = Instant::now();
        m.retain(|x| now.duration_since(x.3) < Duration::from_millis(500));
        m.retain(|x| !(x.0 == t && x.1 == key));
        m.push((t, key.abs(), value, now));
    }
}

/// The moves on track `t` (and from MIDI controllers), taken.
pub fn take_moved(t: usize) -> Vec<(Key, f32)> {
    let Ok(mut m) = MOVED.lock() else { return Vec::new() };
    let now = Instant::now();
    let out = m.iter().filter(|x| x.0.is_none_or(|tt| tt == t) && now.duration_since(x.3) < Duration::from_millis(500)).map(|x| (x.1, x.2)).collect();
    m.clear();
    out
}

/// Whether a recorded move starts a new gesture (one undo step per gesture).
pub fn new_gesture() -> bool {
    let Ok(mut l) = LAST.lock() else { return true };
    let now = Instant::now();
    let fresh = l.is_none_or(|x| now.duration_since(x) > Duration::from_millis(600));
    *l = Some(now);
    fresh
}

/// Learn: Add makes a row for `key` when none has it; Assign gives the selected row `key` (when
/// no row has it yet). Returns the row.
pub fn learn(p: &mut StepPattern, key: Key, name: String, add: bool, selected: usize, order: Option<(u8, bool)>) -> Option<usize> {
    if let Some(k) = p.rows.iter().position(|r| r.opts.target == Some(key)) {
        return Some(k);
    }
    if add {
        let mut row = Row::new(name, 0);
        set_target(&mut row, key);
        crate::stepseq::place_row(p, row, order);
        p.rows.iter().position(|r| r.opts.target == Some(key))
    } else {
        let row = p.rows.get_mut(selected)?;
        assign(row, key, name);
        Some(selected)
    }
}

/// Where a recorded value goes: the step playing at a tick (Live Record), or a step (Step Record).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum At {
    Tick(u32),
    Step(usize),
}

/// Live / Step Record: `value` into the step of `key`'s row (the row made when missing), the
/// step turned on. Returns the row.
pub fn record(p: &mut StepPattern, key: Key, name: String, value: f32, at: At, order: Option<(u8, bool)>) -> Option<usize> {
    let k = learn(p, key, name, true, 0, order)?;
    let n = p.row_len(&p.rows[k]).max(1);
    let rate = p.rows[k].rate.unwrap_or(p.rate).max(1);
    let step = match at {
        At::Tick(t) => (t / rate) as usize % n,
        At::Step(s) => s.min(n - 1),
    };
    let st = &mut p.rows[k].steps[step];
    st.on = true;
    st.velocity = velocity_for(value);
    Some(k)
}

// ---- the project ----------------------------------------------------------------------------------

const PREFIX: &str = "State / Patterns / ";

fn escape(s: &str) -> String {
    s.replace('\\', "\\\\").replace('\n', "\\n")
}

fn unescape(s: &str) -> String {
    let mut out = String::new();
    let mut it = s.chars();
    while let Some(c) = it.next() {
        if c == '\\' {
            match it.next() {
                Some('n') => out.push('\n'),
                Some(x) => out.push(x),
                None => {}
            }
        } else {
            out.push(c);
        }
    }
    out
}

/// The project saved: its pattern regions' patterns with it.
pub fn store(app: &mut App) {
    app.proj.0.retain(|k, _| !k.starts_with(PREFIX));
    let ctx = app.ctx.clone();
    for ((t, r), text) in crate::stepseq::patterns_text(&ctx) {
        app.proj.0.insert(format!("{PREFIX}{t},{r}"), escape(&text));
    }
}

/// A project opened: its pattern regions back in the Step Sequencer.
pub fn after_open(app: &mut App) {
    let saved: Vec<((usize, usize), String)> = app
        .proj
        .0
        .iter()
        .filter_map(|(k, v)| {
            let (t, r) = k.strip_prefix(PREFIX)?.split_once(',')?;
            Some(((t.parse().ok()?, r.parse().ok()?), unescape(v)))
        })
        .collect();
    let ctx = app.ctx.clone();
    for ((t, r), text) in saved {
        if let Some(p) = crate::stepseq::from_text(&text) {
            crate::stepseq::restore(app, &ctx, t, r, p);
        }
    }
}

/// An automation row's parameter as a pattern file line.
pub fn target_line(k: Key) -> String {
    match k.plugin {
        Some((slot, id)) => format!("target\t{}\t{slot}\t{id}\n", k.param),
        None => format!("target\t{}\t-\t-\n", k.param),
    }
}

pub fn parse_target(f: &[&str]) -> Option<Key> {
    let param = f.get(1)?.trim().parse().ok()?;
    let plugin = f.get(2).and_then(|s| s.trim().parse().ok()).zip(f.get(3).and_then(|s| s.trim().parse().ok()));
    Some(Key { param, plugin, rel: false })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cc_row(cc: u32) -> Row {
        let mut r = Row::new(format!("CC {cc}"), 0);
        set_target(&mut r, Key::plugin(MIDI_SLOT, cc));
        r
    }

    fn pattern(rows: Vec<Row>) -> StepPattern {
        let mut p = StepPattern::melodic();
        p.rows = rows;
        p.steps = 16;
        p
    }

    #[test]
    fn automation_rows_play_no_notes_and_write_lanes() {
        let mut r = cc_row(1);
        r.steps[0].on = true;
        r.steps[0].velocity = velocity_for(0.0);
        r.steps[4].on = true;
        r.steps[4].velocity = velocity_for(127.0);
        // (an off step changes nothing)
        r.steps[8].velocity = velocity_for(64.0);
        let p = pattern(vec![r]);
        assert!(p.render(3840, 1).is_empty());
        let lanes = render(&p, 3840, 1);
        assert_eq!(lanes.len(), 1);
        assert_eq!(lanes[0].plugin, Some((MIDI_SLOT, 1)));
        let rate = p.rate;
        assert_eq!(lanes[0].points, vec![(0, 0), (4 * rate, 127)]);
        // Latch by default: stepped
        assert_eq!(lanes[0].steps, vec![0, 4 * rate]);
    }

    #[test]
    fn slide_glides_and_latch_holds_equal_values() {
        let mut r = cc_row(11);
        for k in [0, 2, 4] {
            r.steps[k].on = true;
            r.steps[k].velocity = velocity_for(if k == 4 { 100.0 } else { 20.0 });
        }
        r.opts.auto_mode = Some(AutoMode::Slide);
        let p = pattern(vec![r]);
        let l = &render(&p, p.rate * 16, 0)[0];
        // the repeated value isn't written again; Slide has no stepped segments
        assert_eq!(l.points.len(), 2);
        assert!(l.steps.is_empty());
    }

    #[test]
    fn learn_add_assign_and_record() {
        let mut p = pattern(vec![Row::new("C3", 60)]);
        let vol = Key::channel(automation::VOLUME);
        let k = learn(&mut p, vol, "Volume".into(), true, 0, None).unwrap();
        assert_eq!(p.rows.len(), 2);
        assert!(is_auto_row(&p.rows[k]));
        // a second move of the same control finds its row
        assert_eq!(learn(&mut p, vol, "Volume".into(), true, 0, None), Some(k));
        // Assign: the selected (note) row becomes an automation row of another parameter
        let pan = Key::channel(automation::PAN);
        assert_eq!(learn(&mut p, pan, "Pan".into(), false, 0, None), Some(0));
        assert_eq!(p.rows[0].opts.target, Some(pan));
        // Live Record: the step playing at the tick
        let rate = p.rate;
        record(&mut p, vol, "Volume".into(), 127.0, At::Tick(rate * 3 + 5), None);
        assert!(p.rows[k].steps[3].on && value_of(&p.rows[k].steps[3]) == 127);
        // a parameter without a row gets one
        record(&mut p, Key::plugin(MIDI_SLOT, 1), "Mod".into(), 10.0, At::Step(2), None);
        assert_eq!(p.rows.len(), 3);
    }

    #[test]
    fn sort_by_type_and_row_filters() {
        let mut bend = cc_row(crate::autoext::PITCH_BEND);
        bend.name = "Bend".into();
        let mut plug = Row::new("Cutoff", 0);
        set_target(&mut plug, Key::plugin(2, 5));
        let mut strip = Row::new("Volume", 0);
        set_target(&mut strip, Key::channel(automation::VOLUME));
        let mut p = pattern(vec![plug, strip, bend, cc_row(1), Row::new("C3", 60)]);
        crate::stepinsp::sort_rows(&mut p, 1, true);
        let ranks: Vec<u8> = p.rows.iter().map(type_rank).collect();
        assert_eq!(ranks, [0, 2, 3, 5, 7]);
        assert_eq!(rows_named(&p, "Clear Current Edit Mode Values for All Note Rows"), [0]);
        assert_eq!(rows_named(&p, "Randomize Current Edit Mode Values for All Automation Rows"), [1, 2, 3, 4]);
        assert_eq!(rows_named(&p, "Current Edit Mode for All Rows").len(), 5);
    }

    #[test]
    fn assignment_changes_the_row_type() {
        let mut r = cc_row(1);
        r.steps[3].on = true;
        assign_like(&mut r, crate::stepseq::melodic_row(48));
        assert!(!is_auto_row(&r) && crate::stepseq::is_melodic(&r) && r.steps[3].on && r.pitch == 48);
        assign(&mut r, Key::channel(automation::PAN), "Pan".into());
        assert!(is_auto_row(&r) && !crate::stepseq::is_melodic(&r));
    }

    #[test]
    fn modes_and_labels() {
        assert_eq!(mode_label(Mode::Velocity, false), "Velocity");
        assert_eq!(mode_label(Mode::Velocity, true), "Value");
        assert!(!row_modes(true).contains(&Mode::Gate) && row_modes(false).contains(&Mode::Gate));
        assert_eq!(value_of(&Step { velocity: velocity_for(0.0), ..Step::default() }), 0);
        assert_eq!(value_of(&Step { velocity: velocity_for(127.0), ..Step::default() }), 127);
    }

    #[test]
    fn lanes_replaced_others_kept_and_text_round_trip() {
        let mut lanes = vec![AutoLane { param: automation::PAN, points: vec![(0, 1)], ..Default::default() }, AutoLane { param: 0, plugin: Some((MIDI_SLOT, 1)), points: vec![(0, 9)], ..Default::default() }];
        replace_lanes(&mut lanes, Vec::new(), &[Key::plugin(MIDI_SLOT, 1)]);
        assert_eq!(lanes.len(), 1);
        let mut r = cc_row(74);
        r.steps[1].on = true;
        r.opts.auto_mode = Some(AutoMode::Slide);
        let p = pattern(vec![Row::new("C3", 60), r]);
        let back = crate::stepseq::from_text(&unescape(&escape(&crate::stepseq::to_text(&p)))).unwrap();
        assert_eq!(back.rows[1].opts.target, Some(Key::plugin(MIDI_SLOT, 74)));
        assert!(back.rows[1].steps[1].on && back.rows[0].opts.target.is_none());
    }
}
