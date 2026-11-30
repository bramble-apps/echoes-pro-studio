//! Piano Roll and Event List, part 8:
//!
//! - The Piano Roll's MIDI In button: red when on (step input of the notes played at the
//!   playhead, as the Step Input Keyboard enters them); double-click when off or Option-click
//!   (Alt) when on makes note-editing mode (white outline on red): a note played sets the pitch
//!   and velocity of the selected notes.  The MIDI Out button: notes added, selected, clicked or
//!   whose velocity is dragged are heard.
//! - Functions > Include Non-Note MIDI Events: pitch bend, controllers and aftertouch inside the
//!   span of dragged notes move (or copy) with them.
//! - Copy MIDI Events > Create new Region.
//! - Program change bank select: the Event List's Num column (÷: none, 0-127: sent before the
//!   program change, on controller 32 by default); [`program_messages`] makes the messages.

use egui::{Color32, Rect, Sense, Stroke};
use lg_core::events::{Control, Note};

use crate::app::App;

/// Logic commands handled here (Functions menu of the Piano Roll).
pub const COMMANDS: &[&str] = &["Include Non-Note MIDI Events"];

const INCLUDE_KEY: &str = "Piano Roll / Include Non-Note MIDI Events";
const OUT_KEY: &str = "Piano Roll / MIDI Out";

// ---------------------------------------------------------------- MIDI In / Out

/// What the MIDI In button is doing.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum InMode {
    #[default]
    Off,
    /// Step input of the notes played.
    On,
    /// Note-editing: a note played sets the selected notes' pitch and velocity.
    Edit,
}

fn mode_id() -> egui::Id {
    egui::Id::new("roll8-midi-in")
}

pub fn in_mode(ctx: &egui::Context) -> InMode {
    ctx.data(|d| d.get_temp::<InMode>(mode_id())).unwrap_or_default()
}

pub fn set_in_mode(ctx: &egui::Context, m: InMode) {
    ctx.data_mut(|d| d.insert_temp(mode_id(), m));
}

/// MIDI Out of the Piano Roll (on unless switched off, kept in the project settings).
pub fn midi_out(app: &App) -> bool {
    app.proj.0.get(OUT_KEY).is_none_or(|s| s != "0")
}

pub fn set_midi_out(app: &mut App, on: bool) {
    app.proj.0.insert(OUT_KEY.into(), if on { "1" } else { "0" }.into());
}

/// Plays the note when MIDI Out is on.
pub fn hear(app: &mut App, t: usize, pitch: u8, velocity: u8) {
    if midi_out(app) {
        crate::pianoroll::preview_vel(app, t, pitch, velocity);
    }
}

/// The button: a click toggles; a double-click when off or an Alt-click when on is the
/// note-editing mode.
pub fn in_button(app: &mut App, ui: &mut egui::Ui, r: Rect, id: egui::Id) {
    let mode = in_mode(ui.ctx());
    let resp = ui.interact(r, id.with("midi-in"), Sense::click()).on_hover_text("MIDI In: step input from a MIDI or computer keyboard (double-click, or Option-click when on: note editing)");
    let alt = ui.input(|i| i.modifiers.alt);
    if resp.double_clicked() && mode != InMode::Edit {
        set_in_mode(ui.ctx(), InMode::Edit);
    } else if resp.clicked() && !resp.double_clicked() {
        set_in_mode(ui.ctx(), click(mode, alt));
    }
    let mode = in_mode(ui.ctx());
    let red = Color32::from_rgb(0xd0, 0x30, 0x30);
    let p = ui.painter();
    p.rect_filled(r, 6.0, if mode != InMode::Off { red } else if resp.hovered() { crate::look::button_on() } else { crate::look::group_bg() });
    if mode == InMode::Edit {
        p.rect_stroke(r.shrink(1.0), 6.0, Stroke::new(1.5, Color32::WHITE), egui::StrokeKind::Inside);
    }
    crate::glyphs::paint(p, r, crate::glyphs::ph::PIANO_KEYS, 16.0, if mode != InMode::Off { Color32::WHITE } else { crate::look::text() });
    let _ = app;
}

/// MIDI Out's button.
pub fn out_button(app: &mut App, ui: &mut egui::Ui, r: Rect, id: egui::Id) {
    let on = midi_out(app);
    let resp = ui.interact(r, id.with("midi-out"), Sense::click()).on_hover_text("MIDI Out: notes you add, select or drag the velocity of are heard");
    if resp.clicked() {
        set_midi_out(app, !on);
    }
    let on = midi_out(app);
    let p = ui.painter();
    p.rect_filled(r, 6.0, if on { crate::look::accent() } else if resp.hovered() { crate::look::button_on() } else { crate::look::group_bg() });
    crate::glyphs::paint(p, r, crate::glyphs::ph::SPEAKER_HIGH, 16.0, if on { Color32::WHITE } else { crate::look::text() });
}

/// The mode after a click on the button.
pub fn click(mode: InMode, alt: bool) -> InMode {
    match (mode, alt) {
        (InMode::On, true) => InMode::Edit,
        (InMode::Off, _) => InMode::On,
        _ => InMode::Off,
    }
}

/// Sets pitch and velocity of the notes `sel`.
pub fn apply_edit(notes: &mut [Note], sel: &[usize], pitch: u8, velocity: u8) -> usize {
    let mut n = 0;
    for &i in sel {
        if let Some(x) = notes.get_mut(i) {
            x.pitch = pitch;
            x.velocity = velocity.max(1);
            n += 1;
        }
    }
    n
}

/// A MIDI message reaching the sequencer: with MIDI In on, a note played is entered at the
/// playhead; in note-editing mode it sets the selected notes' pitch and velocity.
pub fn midi_in(app: &mut App, status: u8, a: u8, b: u8) {
    if status & 0xF0 != 0x90 || b == 0 {
        return;
    }
    let ctx = app.ctx.clone();
    match in_mode(&ctx) {
        InMode::Off => {}
        InMode::On => {
            crate::stepinput::enter(app, &ctx, a, Some(b));
        }
        InMode::Edit => {
            let Some((t, r)) = app.selected_region else { return };
            let sel = app.selected_notes.clone();
            if sel.is_empty() {
                return;
            }
            app.checkpoint("MIDI In Note Editing");
            if let Some(rg) = app.project.as_mut().and_then(|p| p.tracks.get_mut(t)?.regions.get_mut(r)) {
                apply_edit(&mut rg.notes, &sel, a, b);
            }
            app.after_edit();
            hear(app, t, a, b);
        }
    }
}

// ---------------------------------------------------------------- non-note events

pub fn include_non_note(app: &App) -> bool {
    app.proj.0.get(INCLUDE_KEY).is_some_and(|s| s == "1")
}

/// Functions > Include Non-Note MIDI Events.
pub fn command(app: &mut App, name: &str) -> bool {
    if name != "Include Non-Note MIDI Events" {
        return false;
    }
    let on = include_non_note(app);
    app.proj.0.insert(INCLUDE_KEY.into(), if on { "0" } else { "1" }.into());
    true
}

pub fn checked(app: &App, label: &str) -> Option<bool> {
    (label == "Include Non-Note MIDI Events").then(|| include_non_note(app))
}

/// Moves (or copies) the pitch bend, controller and aftertouch events whose position (relative
/// to the region, `start` the region's) is inside `span` (absolute ticks, from the first moved
/// note's start to the last one's end) by `delta` ticks.  How many.
pub fn move_events(events: &mut Vec<Control>, start: u32, span: (u32, u32), delta: i64, copy: bool) -> usize {
    if delta == 0 {
        return 0;
    }
    let idx: Vec<usize> = events.iter().enumerate().filter(|(_, e)| matches!(e.kind & 0xF0, 0xA0 | 0xB0 | 0xD0 | 0xE0) && !crate::evsysex::is_meta(e) && start + e.pos >= span.0 && start + e.pos < span.1).map(|(i, _)| i).collect();
    let mut add = Vec::new();
    for &i in &idx {
        let e = events[i];
        let np = (e.pos as i64 + delta).max(0) as u32;
        if copy {
            add.push(Control { pos: np, ..e });
        } else {
            events[i].pos = np;
        }
    }
    let n = idx.len();
    events.extend(add);
    events.sort_by_key(|e| e.pos);
    n
}

/// A finished drag of notes: `orig` the notes before it, `sel` the dragged ones.  With Include
/// Non-Note MIDI Events on, the events under them follow.
pub fn after_note_drag(app: &mut App, t: usize, r: usize, orig: &[Note], sel: &[usize], copy: bool) {
    if !include_non_note(app) {
        return;
    }
    let Some(rg) = app.project.as_mut().and_then(|p| p.tracks.get_mut(t)?.regions.get_mut(r)) else { return };
    let (Some(first), Some(now)) = (sel.first().and_then(|&i| orig.get(i)), sel.first().and_then(|&i| rg.notes.get(i))) else { return };
    let delta = now.pos as i64 - first.pos as i64;
    let a = sel.iter().filter_map(|&i| orig.get(i)).map(|n| n.pos).min().unwrap_or(0);
    let b = sel.iter().filter_map(|&i| orig.get(i)).map(|n| n.pos + n.len).max().unwrap_or(0);
    let start = rg.start;
    move_events(&mut rg.ext.events, start, (a, b), delta, copy);
}

// ---------------------------------------------------------------- Copy MIDI Events: new region

/// Copy MIDI Events with Create new Region: the notes starting in `a..b` (and, with `moving`,
/// removed from the source) go `copies` times, one after the other, into a new MIDI region at
/// `dest` on the same track.  The new region's index.
pub fn copy_to_new_region(app: &mut App, t: usize, r: usize, a: u32, b: u32, dest: u32, copies: u32, moving: bool) -> Option<usize> {
    copy_to_new_region_on(app, t, r, t, a, b, dest, copies, moving)
}

/// Copy MIDI Events' destination track: another selected MIDI track (not an audio one), else
/// the region's own.
pub fn copy_dest_track(app: &App, t: usize) -> usize {
    match app.selected_track {
        Some(s) if s != t && app.project.as_ref().and_then(|p| p.tracks.get(s)).is_some_and(|x| x.kind != lg_core::TrackKind::Audio) => s,
        _ => t,
    }
}

/// As copy_to_new_region, the new region on track `to`.
#[allow(clippy::too_many_arguments)]
pub fn copy_to_new_region_on(app: &mut App, t: usize, r: usize, to: usize, a: u32, b: u32, dest: u32, copies: u32, moving: bool) -> Option<usize> {
    if b <= a || copies == 0 {
        return None;
    }
    app.project.as_ref()?.tracks.get(t)?.regions.get(r)?;
    app.project.as_ref()?.tracks.get(to)?;
    app.checkpoint("Copy MIDI Events");
    let tr = app.project.as_mut()?.tracks.get_mut(t)?;
    let src = tr.regions.get(r)?.clone();
    let len = b - a;
    let source: Vec<Note> = src.notes.iter().copied().filter(|n| n.pos >= a && n.pos < b).collect();
    if source.is_empty() {
        return None;
    }
    let mut notes = Vec::new();
    for k in 0..copies {
        for s in &source {
            notes.push(Note { pos: dest + k * len + (s.pos - a), ..*s });
        }
    }
    notes.sort_by_key(|n| (n.pos, n.pitch));
    let mut events: Vec<Control> = Vec::new();
    for k in 0..copies {
        for e in src.ext.events.iter().filter(|e| matches!(e.kind & 0xF0, 0xA0 | 0xB0 | 0xD0 | 0xE0) && src.start + e.pos >= a && src.start + e.pos < b) {
            events.push(Control { pos: (dest + k * len + (src.start + e.pos - a)).saturating_sub(dest), ..*e });
        }
    }
    events.sort_by_key(|e| e.pos);
    let mut new = src.clone();
    new.name = format!("{} (copy)", src.name);
    new.start = dest;
    new.length = len * copies;
    new.notes = notes;
    new.ext.events = events;
    new.ext.sysex.clear();
    if moving {
        if let Some(rg) = tr.regions.get_mut(r) {
            rg.notes.retain(|n| !(n.pos >= a && n.pos < b));
        }
    }
    let tr = app.project.as_mut()?.tracks.get_mut(to)?;
    tr.regions.push(new);
    let i = tr.regions.len() - 1;
    app.selected_region = Some((to, i));
    app.selected_notes.clear();
    app.after_edit();
    Some(i)
}

/// Copy MIDI Events' Create new Region check box.
pub fn new_region_checkbox(ui: &mut egui::Ui) {
    let id = egui::Id::new("roll8-new-region");
    let mut on = ui.ctx().data(|d| d.get_temp::<bool>(id)).unwrap_or(false);
    ui.label("");
    if ui.checkbox(&mut on, "Create new Region").changed() {
        ui.ctx().data_mut(|d| d.insert_temp(id, on));
    }
}

pub fn new_region(ctx: &egui::Context) -> bool {
    ctx.data(|d| d.get_temp::<bool>(egui::Id::new("roll8-new-region"))).unwrap_or(false)
}

/// The modes that copy or move (not Remove, Rotate, Direct Swap) can put the events in a new region.
pub fn new_region_mode(mode: usize) -> bool {
    use lg_core::functions::CopyMode as M;
    !matches!(M::ALL[mode.min(M::ALL.len() - 1)], M::Remove | M::Rotate | M::DirectSwap)
}

// ---------------------------------------------------------------- program change bank select

/// The bank select a program change event sends (None: ÷, none).  Stored in the event's value
/// byte as bank + 1; 0 is none.
pub fn bank_of(e: &Control) -> Option<u8> {
    // (the program is the data byte, `number`, as Logic's files and the event lanes keep it,
    // shown in the Val column; `value`, shown in the Num column, holds the bank + 1)
    (e.kind & 0xF0 == 0xC0 && e.value > 0).then(|| (e.value - 1).min(127))
}

pub fn bank_value(bank: Option<u8>) -> u8 {
    bank.map_or(0, |b| b.min(127) + 1)
}

/// The MIDI messages a program change event plays: with a bank, controller `bank_cc` (32 by
/// default; Logic's own default) first, then the program change.
pub fn program_messages(e: &Control, bank_cc: u8) -> Vec<[u8; 3]> {
    let mut v = Vec::new();
    if e.kind & 0xF0 != 0xC0 {
        return v;
    }
    if let Some(b) = bank_of(e) {
        v.push([0xB0 | e.channel, bank_cc, b]);
    }
    v.push([0xC0 | e.channel, e.number.min(127), 0]);
    v
}

/// The default controller for bank select.
pub const BANK_SELECT_CC: u8 = 32;

#[cfg(test)]
mod tests {
    use super::*;

    fn note(pos: u32, pitch: u8) -> Note {
        Note { channel: 0, pitch, velocity: 64, pos, len: 100, muted: false }
    }

    #[test]
    fn the_button_cycles_off_on_edit() {
        assert_eq!(click(InMode::Off, false), InMode::On);
        assert_eq!(click(InMode::On, false), InMode::Off);
        assert_eq!(click(InMode::On, true), InMode::Edit);
        assert_eq!(click(InMode::Edit, false), InMode::Off);
    }

    fn midi_region(app: &mut App) -> (usize, usize) {
        let (t, r) = app.project.as_ref().unwrap().tracks.iter().enumerate().find_map(|(t, tr)| tr.regions.iter().position(|x| x.audio.is_none()).map(|r| (t, r))).unwrap();
        app.selected_region = Some((t, r));
        (t, r)
    }

    #[test]
    fn step_input_from_midi_in() {
        let mut app = crate::tm::test_app();
        let (t, r) = midi_region(&mut app);
        let n0 = app.project.as_ref().unwrap().tracks[t].regions[r].notes.len();
        // off: nothing
        set_in_mode(&app.ctx, InMode::Off);
        midi_in(&mut app, 0x90, 61, 90);
        assert_eq!(app.project.as_ref().unwrap().tracks[t].regions[r].notes.len(), n0);
        // on: the note is entered at the playhead and the playhead steps on
        set_in_mode(&app.ctx, InMode::On);
        let at = app.position();
        midi_in(&mut app, 0x90, 61, 90);
        let rg = &app.project.as_ref().unwrap().tracks[t].regions[r];
        assert_eq!(rg.notes.len(), n0 + 1);
        assert!(rg.notes.iter().any(|n| n.pitch == 61 && n.velocity == 90));
        assert!(app.position() > at);
        // a note off does nothing
        midi_in(&mut app, 0x80, 61, 0);
        assert_eq!(app.project.as_ref().unwrap().tracks[t].regions[r].notes.len(), n0 + 1);
        app.undo();
        assert_eq!(app.project.as_ref().unwrap().tracks[t].regions[r].notes.len(), n0);
    }

    #[test]
    fn note_editing_sets_pitch_and_velocity_of_the_selection() {
        let mut app = crate::tm::test_app();
        let (t, r) = midi_region(&mut app);
        {
            let rg = &mut app.project.as_mut().unwrap().tracks[t].regions[r];
            rg.notes = vec![note(0, 60), note(480, 62), note(960, 64)];
        }
        app.selected_notes = vec![0, 2];
        set_in_mode(&app.ctx, InMode::Edit);
        midi_in(&mut app, 0x90, 70, 101);
        let rg = &app.project.as_ref().unwrap().tracks[t].regions[r];
        assert_eq!((rg.notes[0].pitch, rg.notes[0].velocity), (70, 101));
        assert_eq!((rg.notes[2].pitch, rg.notes[2].velocity), (70, 101));
        assert_eq!((rg.notes[1].pitch, rg.notes[1].velocity), (62, 64));
        assert_eq!(rg.notes.len(), 3, "editing, not entering");
        app.undo();
        assert_eq!(app.project.as_ref().unwrap().tracks[t].regions[r].notes[0].pitch, 60);
    }

    #[test]
    fn non_note_events_move_with_the_notes() {
        let ev = |pos, kind| Control { kind, channel: 0, pos, number: 1, value: 10 };
        let mut v = vec![ev(100, 0xB0), ev(150, 0xE0), ev(900, 0xB0), ev(120, 0xC0)];
        // region starts at 1000: notes spanned 1000..1400 move by +480
        assert_eq!(move_events(&mut v, 1000, (1000, 1400), 480, false), 2);
        assert_eq!(v.iter().map(|e| (e.kind, e.pos)).collect::<Vec<_>>(), vec![(0xC0, 120), (0xB0, 580), (0xE0, 630), (0xB0, 900)]);
        // copying leaves the originals
        let mut w = vec![ev(100, 0xB0)];
        assert_eq!(move_events(&mut w, 1000, (1000, 1400), 480, true), 1);
        assert_eq!(w.len(), 2);
        assert_eq!(move_events(&mut w, 1000, (1000, 1400), 0, false), 0);
    }

    #[test]
    fn dragging_notes_carries_events_only_with_the_option_on() {
        let mut app = crate::tm::test_app();
        let (t, r) = midi_region(&mut app);
        let start = {
            let rg = &mut app.project.as_mut().unwrap().tracks[t].regions[r];
            rg.notes = vec![note(rg.start + 480, 60)];
            rg.ext.events = vec![Control { kind: 0xE0, channel: 0, pos: 500, number: 0, value: 80 }];
            rg.start
        };
        let orig = app.project.as_ref().unwrap().tracks[t].regions[r].notes.clone();
        app.project.as_mut().unwrap().tracks[t].regions[r].notes[0].pos = start + 960;
        after_note_drag(&mut app, t, r, &orig, &[0], false);
        assert_eq!(app.project.as_ref().unwrap().tracks[t].regions[r].ext.events[0].pos, 500, "off: not moved");
        assert!(command(&mut app, "Include Non-Note MIDI Events"));
        assert_eq!(checked(&app, "Include Non-Note MIDI Events"), Some(true));
        after_note_drag(&mut app, t, r, &orig, &[0], false);
        assert_eq!(app.project.as_ref().unwrap().tracks[t].regions[r].ext.events[0].pos, 980);
    }

    #[test]
    fn copy_midi_events_onto_another_selected_track() {
        let mut app = crate::tm::test_app();
        let (t, r) = midi_region(&mut app);
        let start = {
            let tr = &mut app.project.as_mut().unwrap().tracks[t];
            let s = tr.regions[r].start;
            tr.regions[r].notes = vec![note(s, 60), note(s + 480, 62)];
            s
        };
        let mut other = lg_core::Track::new("Other", lg_core::TrackKind::Instrument);
        other.regions.clear();
        app.project.as_mut().unwrap().tracks.push(other);
        let to = app.project.as_ref().unwrap().tracks.len() - 1;
        app.selected_track = Some(t);
        assert_eq!(copy_dest_track(&app, t), t);
        app.selected_track = Some(to);
        assert_eq!(copy_dest_track(&app, t), to);
        let i = copy_to_new_region_on(&mut app, t, r, to, start, start + 960, start + 3840, 1, false).unwrap();
        let p = app.project.as_ref().unwrap();
        assert_eq!(p.tracks[to].regions[i].notes.len(), 2);
        assert_eq!(p.tracks[to].regions[i].start, start + 3840);
        assert_eq!(p.tracks[t].regions[r].notes.len(), 2, "copied, not moved");
        app.undo();
        assert!(app.project.as_ref().unwrap().tracks[to].regions.is_empty());
    }

    #[test]
    fn copy_midi_events_into_a_new_region() {
        let mut app = crate::tm::test_app();
        let (t, r) = midi_region(&mut app);
        let (start, nregs) = {
            let tr = &mut app.project.as_mut().unwrap().tracks[t];
            let s = tr.regions[r].start;
            tr.regions[r].notes = vec![note(s, 60), note(s + 480, 62), note(s + 3000, 64)];
            (s, tr.regions.len())
        };
        let new = copy_to_new_region(&mut app, t, r, start, start + 1000, start + 100_000, 2, false).unwrap();
        let tr = &app.project.as_ref().unwrap().tracks[t];
        assert_eq!(tr.regions.len(), nregs + 1);
        assert_eq!(tr.regions[new].start, start + 100_000);
        assert_eq!(tr.regions[new].notes.iter().map(|n| (n.pos - (start + 100_000), n.pitch)).collect::<Vec<_>>(), vec![(0, 60), (480, 62), (1000, 60), (1480, 62)]);
        assert_eq!(tr.regions[r].notes.len(), 3, "a copy leaves the source");
        // moving takes them out of the source
        let new2 = copy_to_new_region(&mut app, t, r, start, start + 1000, start + 200_000, 1, true).unwrap();
        let tr = &app.project.as_ref().unwrap().tracks[t];
        assert_eq!(tr.regions[r].notes.len(), 1);
        assert_eq!(tr.regions[new2].notes.len(), 2);
        app.undo();
        assert_eq!(app.project.as_ref().unwrap().tracks[t].regions.len(), nregs + 1);
    }

    #[test]
    fn bank_select_comes_before_the_program_change() {
        // program 17 (Val), no bank (Num ÷)
        let pc = |value| Control { kind: 0xC0, channel: 2, pos: 0, number: 17, value };
        assert_eq!(bank_of(&pc(0)), None);
        assert_eq!(program_messages(&pc(0), BANK_SELECT_CC), vec![[0xC2, 17, 0]]);
        let e = pc(bank_value(Some(5)));
        assert_eq!(bank_of(&e), Some(5));
        assert_eq!(program_messages(&e, BANK_SELECT_CC), vec![[0xB2, 32, 5], [0xC2, 17, 0]]);
        assert_eq!(program_messages(&e, 0)[0][1], 0);
        assert_eq!(program_messages(&pc(bank_value(Some(0))), 32).len(), 2);
        assert_eq!(bank_value(Some(127)), 128);
    }
}
