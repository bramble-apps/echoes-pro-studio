//! MPE (MIDI Polyphonic Expression) through the engine, recording and the project.
//!
//! Logic (guide, "Use MPE with software instruments"): instruments with MIDI Mono Mode take an MPE
//! controller, each note on its own channel, the base channel for every note. Studio does that
//! (the instruments' own Mono Mode, lg-synth), and per the MPE spec also lets every other
//! instrument with per-voice expression follow the zones an input sets up with the MPE
//! Configuration Message (RPN 6) and RPN 0 bend ranges (lg_dsp::mpe, lg-synth poly.rs).
//!
//! Here:
//! - the engine keeps each track's zones (from RPN 6 / RPN 0 on the way to its instrument, or the
//!   project) and hands them to the instrument when it is built;
//! - region playback keeps each note's channel and release velocity (`EngineMpe::on` / `off`),
//!   so a recorded MPE performance plays back on its member channels;
//! - recording keeps each note's channel, every controller, pitch bend and pressure message with
//!   its channel, and release velocities (`record_*`, `attach_recorded`);
//! - Studio's region sidecar saves them (`extras_text` / `apply_extras`), with each track's zones.

use std::collections::HashMap;
use std::sync::Mutex;

use lg_core::events::{Control, Note};
use lg_dsp::mpe::{Rpn, RpnParser, Zones};

use crate::app::App;

pub const COMMANDS: &[&str] = &[];

/// A SoundFont track's MPE note: a member channel played by its own synthesizer (the same
/// SoundFont), so the note can have its own slide (a tone tilt) and lift (an earlier fade) —
/// rustysynth has no CC 74 or release-velocity hook of its own.
pub struct SfNote {
    synth: rustysynth::Synthesizer,
    fx: lg_synth::poly::NoteFx,
    timbre: Option<f32>,
    program: u8,
}

/// The engine's MPE state (a field of `EngineExt`).
#[derive(Default)]
pub struct EngineMpe {
    /// Each track's zones (by track index).
    pub zones: Vec<Zones>,
    rpn: Vec<RpnParser>,
    /// Region notes not on channel 1, by track: (start tick, pitch) → channel.
    pub on: Vec<HashMap<(u32, u8), u8>>,
    /// Region notes' ends: (end tick, pitch) → (channel, release velocity, 0 = none).
    pub off: Vec<HashMap<(u32, u8), (u8, u8)>>,
    /// SoundFont tracks' member-channel notes: (track, channel) → its synthesizer.
    pub sf: HashMap<(usize, u8), SfNote>,
    /// A release velocity handed over for the next key-up on a SoundFont track: (track, ch, pitch, vel).
    pub sf_lift: Option<(usize, u8, u8, u8)>,
}

impl EngineMpe {
    pub fn zones(&self, t: usize) -> Zones {
        self.zones.get(t).copied().unwrap_or_default()
    }
    pub fn set_zones(&mut self, t: usize, z: Zones) {
        if self.zones.len() <= t {
            self.zones.resize(t + 1, Zones::default());
        }
        self.zones[t] = z;
    }
    /// A controller on its way to track `t`'s instrument on channel `ch`: Some(zones) when it
    /// completed an MPE Configuration Message or a zone's bend range (RPN 0).
    pub fn controller(&mut self, t: usize, ch: u8, cc: u8, value: u8) -> Option<Zones> {
        if !matches!(cc, 6 | 38 | 98..=101) {
            return None;
        }
        if self.rpn.len() <= t {
            self.rpn.resize(t + 1, RpnParser::default());
        }
        let mut z = self.zones(t);
        match self.rpn[t].controller(ch, cc, value)? {
            Rpn::Mcm(n) => z.configure(ch, n),
            Rpn::BendRange(r) => {
                z.zone_of(ch)?;
                z.set_range(ch, r);
            }
        }
        self.set_zones(t, z);
        Some(z)
    }
    /// The channel a region note starting at `start` plays on (None: the track's own, channel 1).
    pub fn note_channel(&self, t: usize, start: u32, pitch: u8) -> Option<u8> {
        self.on.get(t)?.get(&(start, pitch)).copied()
    }
    /// The channel and release velocity of a region note ending at `end`.
    pub fn note_end(&self, t: usize, end: u32, pitch: u8) -> Option<(u8, u8)> {
        self.off.get(t)?.get(&(end, pitch)).copied()
    }
    /// The notes of every track as they play: (track, start, end, pitch, channel, release).
    pub fn set_notes(&mut self, n: usize, notes: &[(usize, u32, u32, u8, u8, u8)]) {
        self.on = vec![HashMap::new(); n];
        self.off = vec![HashMap::new(); n];
        for &(t, s, e, p, c, rel) in notes {
            if t >= n {
                continue;
            }
            if c != 0 {
                self.on[t].insert((s, p), c);
            }
            self.off[t].insert((e, p), (c, rel));
        }
    }
}

/// Channel `ch` of track `t` is an MPE member channel: Logic's MIDI Mono Mode (a channel other
/// than the base) or a zone the input set up.
pub fn is_member(e: &crate::audio::Engine, t: usize, ins: &dyn lg_dsp::Instrument, ch: u8) -> bool {
    match crate::mixplus::mono_mode_base(ins) {
        Some(b) => b != ch,
        None => ins.takes_mpe() && e.ext.mpe.zones(t).is_member(ch),
    }
}

// ---------------------------------------------------------------- the MPE switch

/// The MPE switch's choices (Track inspector, for instruments without Logic's MIDI Mono Mode).
pub const MODES: [&str; 3] = ["Off", "On (lower zone)", "On (upper zone)"];

/// The switch as the track's zones say: 0 Off, 1 lower zone, 2 upper zone; and the members'
/// bend range.
pub fn mode_of(z: &Zones) -> (usize, f32) {
    match (z.lower, z.upper) {
        (Some(l), _) => (1, l.member_range),
        (None, Some(u)) => (2, u.member_range),
        _ => (0, lg_dsp::mpe::DEFAULT_MEMBER_RANGE),
    }
}

/// The zones the switch makes: all 15 member channels, `range` semitones.
pub fn zones_for(mode: usize, range: f32) -> Zones {
    let mut z = Zones::default();
    match mode {
        1 => z.configure(0, 15),
        2 => z.configure(15, 15),
        _ => {}
    }
    for x in [z.lower.as_mut(), z.upper.as_mut()].into_iter().flatten() {
        x.member_range = range.clamp(0.0, 96.0);
    }
    z
}

/// Sets track `t`'s MPE zones in the engine and hands them to its instrument (or its SoundFont
/// channels' bend range).
pub fn set_track_zones(e: &mut crate::audio::Engine, t: usize, z: Zones) {
    e.ext.mpe.set_zones(t, z);
    if let Some(ins) = e.units.get_mut(t).and_then(|u| u.instrument.as_mut()) {
        ins.mpe_zones(z);
    } else if let Some(Some(s)) = e.synths.get_mut(t) {
        soundfont_zones(s, e.tracks.get(t).map_or(0, |x| x.program), z);
    }
}

/// The track's instrument has Logic's MIDI Mono Mode (its own MPE setting).
fn has_mono_mode(e: &crate::audio::Engine, t: usize) -> bool {
    e.units.get(t).and_then(|u| u.instrument.as_ref()).is_some_and(|i| i.params().iter().any(|p| p.name == "MIDI Mono Mode" || p.name == "MIDI Mono Mode (MPE)"))
}

/// The Track inspector's MPE rows: MPE (Off / On (lower zone) / On (upper zone)) and, when on,
/// MPE Bend Range (0–96, 48). Instruments with MIDI Mono Mode keep Logic's setting in their
/// extended parameters instead. An MPE Configuration Message (RPN 6) sets these too.
pub fn inspector_rows(app: &mut App, ui: &mut egui::Ui, area: egui::Rect, mut y: f32, t: usize) -> f32 {
    let (native, z) = {
        let e = app.engine.lock().unwrap_or_else(|e| e.into_inner());
        (has_mono_mode(&e, t), e.ext.mpe.zones(t))
    };
    if native {
        return y;
    }
    let p = ui.painter().clone();
    let (mode, range) = mode_of(&z);
    let row = crate::inspector::ROW;
    let slot = |y: f32| crate::inspector::slot_rect(area, y);
    crate::inspector::label(&p, area, y, "MPE");
    let mut next = (mode, range);
    if let Some(k) = crate::widgets::choice_slot(ui, slot(y), ui.scope_id().with(("mpe-mode", t)), mode, &MODES) {
        next.0 = k;
    }
    y += row;
    if mode != 0 {
        crate::inspector::label(&p, area, y, "MPE Bend Range");
        let mut r = range;
        if crate::widgets::value_slot(ui, slot(y), ui.scope_id().with(("mpe-range", t)), &mut r, 0.0, 96.0, 48.0, 1.0, &|v| format!("{v:.0}")) {
            next.1 = r.round();
        }
        y += row;
    }
    if next != (mode, range) {
        let z = zones_for(next.0, next.1);
        set_track_zones(&mut app.engine.lock().unwrap_or_else(|e| e.into_inner()), t, z);
        app.dirty = true;
    }
    y
}

/// LG_MPE=1 (checks, the critic's snapshots): the selected region becomes an MPE take (its notes
/// on member channels 2, 3 …, each with a bend and a CC 74 curve), its first note selected,
/// the MIDI Draw lane on Pitch Bend (LG_MPE_LANE=0xD0 / 74 for pressure / CC 74), and the
/// track's MPE switch on (lower zone).
pub fn check_hook(app: &mut App) {
    if std::env::var("LG_MPE").ok().as_deref() != Some("1") {
        return;
    }
    let Some((t, r)) = app.selected_region else { return };
    let Some(rg) = app.project.as_mut().and_then(|p| p.tracks.get_mut(t)?.regions.get_mut(r)) else { return };
    let start = rg.start;
    for (k, n) in rg.notes.iter_mut().enumerate() {
        let ch = 1 + (k % 15) as u8;
        n.channel = ch;
        let (a, len) = (n.pos - start, n.len.max(60));
        for s in 0..8u32 {
            let at = a + len * s / 8;
            let bend = (8192.0 + 2000.0 * (s as f32 * 0.8).sin() * if k % 2 == 0 { 1.0 } else { -0.6 }) as i32;
            rg.ext.events.push(lg_core::regions::bend_event(at, ch, bend as i16 - 8192));
            rg.ext.events.push(Control { kind: 0xB0, channel: ch, pos: at, number: 74, value: (40 + s * 10) as u8 });
            rg.ext.events.push(Control { kind: 0xD0, channel: ch, pos: at, number: (30 + s * 12) as u8, value: (30 + s * 12) as u8 });
        }
    }
    rg.ext.events.sort_by_key(|e| e.pos);
    app.selected_notes = vec![0];
    app.inspector_track_open = true;
    app.midi.velocity_lane = true;
    app.arr.lane = Some(match std::env::var("LG_MPE_LANE").ok().as_deref() {
        Some("0xD0") => (0xD0, 0),
        Some("74") => (0xB0, 74),
        _ => (0xE0, 0),
    });
    set_track_zones(&mut app.engine.lock().unwrap_or_else(|e| e.into_inner()), t, zones_for(1, 48.0));
    app.load_engine();
}

// ---------------------------------------------------------------- SoundFont tracks

/// A SoundFont track's synthesizer for MPE: every member channel plays the track's program, with
/// the zone's bend range (RPN 0); channel 10 stays the drum channel.
pub fn soundfont_zones(s: &mut rustysynth::Synthesizer, program: u8, z: Zones) {
    for c in 0..16u8 {
        if c == 9 || !z.is_member(c) {
            continue;
        }
        let r = z.member_zone(c).map_or(2.0, |m| m.member_range).clamp(0.0, 96.0);
        s.process_midi_message(c as i32, 0xC0, program as i32, 0);
        for (cc, v) in [(101, 0), (100, 0), (6, r as i32), (38, ((r.fract()) * 100.0) as i32), (101, 127), (100, 127)] {
            s.process_midi_message(c as i32, 0xB0, cc, v);
        }
    }
}

/// Channel `ch` of SoundFont track `t` is an MPE member channel (its notes get their own synth).
pub fn sf_member(e: &crate::audio::Engine, t: usize, ch: u8) -> bool {
    e.units.get(t).is_none_or(|u| u.instrument.is_none()) && e.synths.get(t).is_some_and(|s| s.is_some()) && e.ext.mpe.zones(t).is_member(ch)
}

fn sf_note<'a>(e: &'a mut crate::audio::Engine, t: usize, ch: u8) -> Option<&'a mut SfNote> {
    let program = e.tracks.get(t).map_or(0, |x| x.program);
    let range = e.ext.mpe.zones(t).member_zone(ch).map_or(48.0, |z| z.member_range);
    if !e.ext.mpe.sf.contains_key(&(t, ch)) {
        let sf = e.sf.clone()?;
        let settings = rustysynth::SynthesizerSettings::new(crate::audio::rate() as i32);
        let synth = rustysynth::Synthesizer::new(&sf, &settings).ok()?;
        e.ext.mpe.sf.insert((t, ch), SfNote { synth, fx: Default::default(), timbre: None, program: 255 });
    }
    let n = e.ext.mpe.sf.get_mut(&(t, ch))?;
    if n.program != program {
        n.program = program;
        n.synth.process_midi_message(0, 0xC0, program as i32, 0);
        for (cc, v) in [(101, 0), (100, 0), (6, range as i32), (38, (range.fract() * 100.0) as i32), (101, 127), (100, 127)] {
            n.synth.process_midi_message(0, 0xB0, cc, v);
        }
    }
    Some(n)
}

/// A SoundFont track's MPE note on or off (its member channel's own synthesizer).
pub fn sf_note_on(e: &mut crate::audio::Engine, t: usize, ch: u8, pitch: u8, vel: u8) {
    let timbre = e.ext.mpe.sf.get(&(t, ch)).and_then(|n| n.timbre);
    if let Some(n) = sf_note(e, t, ch) {
        n.fx.start();
        n.timbre = timbre;
        n.synth.note_on(0, pitch as i32, vel as i32);
    }
}

pub fn sf_note_off(e: &mut crate::audio::Engine, t: usize, ch: u8, pitch: u8) {
    let lift = match e.ext.mpe.sf_lift.take() {
        Some((tt, c, p, v)) if tt == t && c == ch && p == pitch => Some(v),
        _ => None,
    };
    let rate = crate::audio::rate() as f32;
    if let Some(n) = e.ext.mpe.sf.get_mut(&(t, ch)) {
        n.synth.note_off(0, pitch as i32);
        n.fx.release(lift, rate);
    }
}

/// A member channel's message on a SoundFont track: pitch bend (`cc` 128), CC 74 (slide, the
/// tone tilt), pressure (`cc` 129: level, CC 11), other controllers as they are.
pub fn sf_control(e: &mut crate::audio::Engine, t: usize, ch: u8, cc: u8, value: u16) {
    if cc == 74 {
        if let Some(n) = sf_note(e, t, ch) {
            n.timbre = Some(value.min(127) as f32 / 127.0);
        }
        return;
    }
    let Some(n) = sf_note(e, t, ch) else { return };
    match cc {
        128 => n.synth.process_midi_message(0, 0xE0, (value & 0x7F) as i32, (value >> 7) as i32),
        129 => n.synth.process_midi_message(0, 0xB0, 11, value.min(127) as i32),
        _ => n.synth.process_midi_message(0, 0xB0, cc as i32, value.min(127) as i32),
    }
}

/// Adds track `t`'s MPE notes (their own synthesizers, slide and lift) into `l` / `r`.
pub fn sf_render(e: &mut crate::audio::Engine, t: usize, l: &mut [f32], r: &mut [f32]) {
    let rate = crate::audio::rate() as f32;
    let n = l.len().min(r.len());
    let (mut a, mut b) = (vec![0.0f32; n], vec![0.0f32; n]);
    for ((tt, _), note) in e.ext.mpe.sf.iter_mut() {
        if *tt != t {
            continue;
        }
        a.fill(0.0);
        b.fill(0.0);
        note.synth.render(&mut a, &mut b);
        note.fx.block(&mut a, &mut b, note.timbre, rate);
        for k in 0..n {
            l[k] += a[k];
            r[k] += b[k];
        }
    }
}

/// The SoundFont channel a note or message on `ch` plays on: an MPE member channel its own
/// (channel 10, the drums, excepted), else the track's.
pub fn soundfont_channel(z: &Zones, ch: u8, track_ch: u8) -> u8 {
    if z.is_member(ch) && ch != 9 {
        ch
    } else {
        track_ch
    }
}

// ---------------------------------------------------------------- recording

/// What a recording keeps besides notes: (song tick, channel message bytes); release
/// velocities: (note start tick, channel, pitch, velocity).
#[derive(Default)]
struct Pending {
    controls: Vec<(f64, [u8; 3])>,
    release: Vec<(f64, u8, u8, u8)>,
}

static PENDING: Mutex<Option<Pending>> = Mutex::new(None);

fn with_pending<R>(f: impl FnOnce(&mut Pending) -> R) -> R {
    let mut g = PENDING.lock().unwrap_or_else(|e| e.into_inner());
    f(g.get_or_insert_with(Pending::default))
}

/// A controller, pitch bend or channel pressure played while recording (sequencer_in).
pub fn record_control(app: &App, status: u8, a: u8, b: u8) {
    if !app.recording() || !matches!(status & 0xF0, 0xB0 | 0xD0 | 0xE0 | 0xA0) {
        return;
    }
    let at = app.position();
    with_pending(|p| p.controls.push((at, [status, a, b])));
}

/// A note-off with a release velocity while recording (the note began at `start`).
pub fn record_release(app: &App, start: f64, ch: u8, pitch: u8, vel: u8) {
    if !app.recording() || vel == 0 {
        return;
    }
    with_pending(|p| p.release.push((start, ch & 15, pitch, vel.min(127))));
}

/// The channel each key last came in on from the MIDI input (Live record MPE), and the member
/// channels' expression messages since the Step Sequencer last took them.
static LIVE_CH: Mutex<[u8; 128]> = Mutex::new([0; 128]);
static LIVE_EXPR: Mutex<Vec<[u8; 3]>> = Mutex::new(Vec::new());

/// A key played on `ch` (live.rs).
pub fn live_note_in(ch: u8, pitch: u8) {
    if let Ok(mut g) = LIVE_CH.lock() {
        g[pitch as usize & 127] = ch & 15;
    }
}

/// The member channel key `pitch` came in on (None: channel 1 or 16, a manager channel).
pub fn live_member_channel(pitch: u8) -> Option<u8> {
    let c = LIVE_CH.lock().ok()?[pitch as usize & 127];
    (c != 0 && c != 15).then_some(c)
}

/// A pitch bend, pressure or CC 74 from the input on a member channel (live.rs).
pub fn live_expression_in(status: u8, a: u8, b: u8) {
    let ch = status & 0x0F;
    let expr = matches!(status & 0xF0, 0xD0 | 0xE0) || (status & 0xF0 == 0xB0 && a == 74);
    if ch == 0 || ch == 15 || !expr {
        return;
    }
    if let Ok(mut g) = LIVE_EXPR.lock() {
        if g.len() >= 4096 {
            g.remove(0);
        }
        g.push([status, a, b]);
    }
}

pub fn take_live_expression() -> Vec<[u8; 3]> {
    LIVE_EXPR.lock().map(|mut g| std::mem::take(&mut *g)).unwrap_or_default()
}

pub fn clear_pending() {
    *PENDING.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

/// A channel message as a region event at `pos` (ticks from the region's start). Pressure keeps
/// its value in both bytes (Studio's file reader and MIDI import disagree on which one).
pub fn control_of(m: [u8; 3], pos: u32) -> Option<Control> {
    let (kind, channel) = (m[0] & 0xF0, m[0] & 0x0F);
    Some(match kind {
        0xB0 | 0xA0 => Control { kind, channel, pos, number: m[1], value: m[2] },
        0xE0 => Control { kind, channel, pos, number: m[1], value: m[2] },
        0xD0 => Control { kind, channel, pos, number: m[1], value: m[1] },
        _ => return None,
    })
}

/// The recorded controllers and release velocities into the regions of track `t` that hold
/// their times (the take just placed). True when something went in.
pub fn put_into(tracks: &mut [lg_core::Track], t: usize, controls: &[(f64, [u8; 3])], release: &[(f64, u8, u8, u8)]) -> bool {
    let Some(tr) = tracks.get_mut(t) else { return false };
    let mut any = false;
    let find = |tr: &lg_core::Track, at: u32| tr.regions.iter().rposition(|r| r.audio.is_none() && at >= r.start && at < r.start + r.length.max(1));
    for (at, m) in controls {
        let at = at.max(0.0) as u32;
        let Some(k) = find(tr, at) else { continue };
        let r = &mut tr.regions[k];
        if let Some(c) = control_of(*m, at - r.start) {
            r.ext.events.push(c);
            any = true;
        }
    }
    for &(start, ch, pitch, vel) in release {
        let at = start.max(0.0) as u32;
        let Some(k) = find(tr, at) else { continue };
        let r = &mut tr.regions[k];
        // (the note as placed: the nearest one on that channel and key)
        let pos = r.notes.iter().filter(|n| n.channel == ch && n.pitch == pitch).map(|n| n.pos).min_by_key(|p| p.abs_diff(at)).unwrap_or(at);
        r.ext.release.retain(|e| !(e.0 == pos - r.start && e.1 == ch && e.2 == pitch));
        r.ext.release.push((pos - r.start, ch, pitch, vel));
        any = true;
    }
    for r in tr.regions.iter_mut() {
        r.ext.events.sort_by_key(|e| e.pos);
    }
    any
}

/// When a take is placed on track `t`: what was kept while recording goes into its regions.
pub fn attach_recorded(app: &mut App, t: usize) -> bool {
    let Some(p) = PENDING.lock().unwrap_or_else(|e| e.into_inner()).take() else { return false };
    if p.controls.is_empty() && p.release.is_empty() {
        return false;
    }
    let done = app.project.as_mut().is_some_and(|pr| put_into(&mut pr.tracks, t, &p.controls, &p.release));
    if done {
        app.after_edit();
    }
    done
}

// ---------------------------------------------------------------- playback

/// A region note as it plays (load_engine): its channel and release velocity, kept when they
/// are not the plain defaults.
pub fn note_meta(r: &lg_core::Region, n: &Note) -> Option<(u8, u8)> {
    let rel = if r.ext.release.is_empty() { None } else { lg_core::regions::release_of(&r.ext, r.start, n, lg_core::events::PPQ / 4) };
    (n.channel != 0 || rel.is_some()).then(|| (n.channel & 15, rel.unwrap_or(0)))
}

// ---------------------------------------------------------------- per-note expression lanes

/// The note whose own expression a MIDI Draw lane of `kind` shows (spec, not shown in the
/// guide): one note of an MPE region selected (notes on several channels), the lane a pitch
/// bend, pressure or controller one. Positions from the region's start.
pub fn lane_note(app: &App, ti: usize, ri: usize, kind: u8) -> Option<Note> {
    if !matches!(kind & 0xF0, 0xB0 | 0xD0 | 0xE0 | 0xA0) || app.selected_notes.len() != 1 {
        return None;
    }
    let r = app.project.as_ref()?.tracks.get(ti)?.regions.get(ri)?;
    if !lg_core::regions::multi_channel(r) {
        return None;
    }
    let n = *r.notes.get(app.selected_notes[0])?;
    Some(Note { pos: n.pos.saturating_sub(r.start), ..n })
}

pub fn lane_note_label(n: Note) -> String {
    format!("{} (Ch {})", crate::app::note_name(n.pitch), n.channel as u32 + 1)
}

// ---------------------------------------------------------------- Studio's sidecar

fn is_meta(c: &Control) -> bool {
    crate::evsysex::is_meta(c)
}

/// Saved region data: release velocities ("mpr"), the channel events of regions the Logic file
/// can't hold ("mpc": recorded regions, MPE regions), each track's zones ("mpz").
pub fn extras_text(p: &lg_core::Project) -> String {
    let mut out = String::new();
    for (t, tr) in p.tracks.iter().enumerate() {
        for (r, x) in tr.regions.iter().enumerate() {
            for e in &x.ext.release {
                out += &format!("mpr\t{t}\t{r}\t{}\t{}\t{}\t{}\t{}\n", x.start, e.0, e.1, e.2, e.3);
            }
            if x.audio.is_none() && (x.source.is_none() || lg_core::regions::multi_channel(x)) {
                for c in x.ext.events.iter().filter(|c| !is_meta(c)) {
                    out += &format!("mpc\t{t}\t{r}\t{}\t{}\t{}\t{}\t{}\t{}\n", x.start, c.kind, c.channel, c.pos, c.number, c.value);
                }
            }
        }
    }
    out
}

pub fn apply_extras(p: &mut lg_core::Project, text: &str) -> bool {
    let mut any = false;
    let mut replaced: Vec<(usize, usize)> = Vec::new();
    for l in text.lines() {
        let w: Vec<&str> = l.split('\t').collect();
        let num = |i: usize| w.get(i).and_then(|x| x.parse::<u32>().ok());
        let (Some(t), Some(r), Some(start)) = (num(1), num(2), num(3)) else { continue };
        let (t, r) = (t as usize, r as usize);
        let Some(rg) = p.tracks.get_mut(t).and_then(|x| x.regions.get_mut(r)).filter(|x| x.start == start) else { continue };
        match w[0] {
            "mpr" => {
                let (Some(pos), Some(ch), Some(pitch), Some(vel)) = (num(4), num(5), num(6), num(7)) else { continue };
                rg.ext.release.push((pos, ch as u8, pitch as u8, vel as u8));
                any = true;
            }
            "mpc" => {
                let (Some(kind), Some(ch), Some(pos), Some(number), Some(value)) = (num(4), num(5), num(6), num(7), num(8)) else { continue };
                // (the sidecar's events replace what the file gave the region)
                if !replaced.contains(&(t, r)) {
                    rg.ext.events.retain(is_meta);
                    replaced.push((t, r));
                }
                rg.ext.events.push(Control { kind: kind as u8, channel: ch as u8, pos, number: number as u8, value: value as u8 });
                any = true;
            }
            _ => {}
        }
    }
    for (t, r) in replaced {
        if let Some(rg) = p.tracks.get_mut(t).and_then(|x| x.regions.get_mut(r)) {
            rg.ext.events.sort_by_key(|e| e.pos);
        }
    }
    any
}

/// Each track's zones as sidecar lines ("mpz", track index, lower members, upper members, lower
/// member range, upper member range).
pub fn zone_lines(e: &crate::audio::Engine) -> String {
    let mut out = String::new();
    for (t, z) in e.ext.mpe.zones.iter().enumerate().filter(|(_, z)| z.any()) {
        let m = |x: Option<lg_dsp::mpe::Zone>| x.map_or((0, 48.0), |z| (z.members, z.member_range));
        let (lm, lr) = m(z.lower);
        let (um, ur) = m(z.upper);
        out += &format!("mpz\t{t}\t{lm}\t{um}\t{lr}\t{ur}\n");
    }
    out
}

pub fn apply_zone_lines(e: &mut crate::audio::Engine, text: &str) {
    for l in text.lines().filter(|l| l.starts_with("mpz\t")) {
        let w: Vec<f32> = l.split('\t').skip(1).filter_map(|x| x.parse().ok()).collect();
        if w.len() < 5 {
            continue;
        }
        let mut z = Zones::default();
        z.configure(0, w[1] as u8);
        z.configure(15, w[2] as u8);
        if let Some(l) = z.lower.as_mut() {
            l.member_range = w[3];
        }
        if let Some(u) = z.upper.as_mut() {
            u.member_range = w[4];
        }
        e.ext.mpe.set_zones(w[0] as usize, z);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use lg_core::project::Region;

    fn region(notes: Vec<Note>) -> Region {
        Region { name: "r".into(), start: 3840, length: 3840, notes, audio: None, muted: false, source: None, origin: None, props: Default::default(), ext: Default::default() }
    }

    #[test]
    fn rpn6_on_the_way_to_the_instrument_sets_the_track_zone() {
        let mut m = EngineMpe::default();
        let mut got = None;
        for (c, cc, v) in lg_dsp::mpe::mcm(0, 15) {
            if let Some(z) = m.controller(2, c, cc, v) {
                got = Some(z);
            }
        }
        let z = got.unwrap();
        assert!(z.is_member(5) && !z.is_member(0));
        assert_eq!(m.zones(2), z);
        assert!(!m.zones(0).any());
        // ordinary controllers pass by
        assert_eq!(m.controller(2, 3, 74, 10), None);
    }

    #[test]
    fn recorded_expression_goes_into_the_take_and_round_trips_the_sidecar() {
        let mut p = lg_core::Project::default();
        let n = |ch: u8, pitch: u8, pos: u32| Note { channel: ch, pitch, velocity: 90, pos, len: 480, muted: false };
        p.tracks.push(lg_core::Track { name: "MPE".into(), kind: lg_core::TrackKind::Instrument, channel: 0, row: 0, regions: vec![region(vec![n(1, 60, 3840), n(2, 64, 3900), n(3, 67, 4000)])], volume_db: 0.0, pan: 0.0, mute: false, solo: false, plugins: Vec::new(), automation: Vec::new(), extra: Default::default() });
        let controls = [(3850.0, [0xE1, 0, 80]), (3910.0, [0xD2, 70, 0]), (4010.0, [0xB3, 74, 100])];
        let release = [(3840.0, 1, 60, 30), (4000.0, 3, 67, 110)];
        assert!(put_into(&mut p.tracks, 0, &controls, &release));
        let r = &p.tracks[0].regions[0];
        assert_eq!(r.ext.events.len(), 3);
        assert_eq!((r.ext.events[1].kind, r.ext.events[1].channel, r.ext.events[1].value), (0xD0, 2, 70));
        assert_eq!(lg_core::regions::release_of(&r.ext, r.start, &r.notes[2], 0), Some(110));
        assert!(lg_core::regions::multi_channel(r));
        // saved and read back into a fresh copy of the region
        let text = extras_text(&p);
        let mut q = p.clone();
        q.tracks[0].regions[0].ext = Default::default();
        assert!(apply_extras(&mut q, &text));
        assert_eq!(q.tracks[0].regions[0].ext.events, p.tracks[0].regions[0].ext.events);
        assert_eq!(q.tracks[0].regions[0].ext.release, p.tracks[0].regions[0].ext.release);
        // MIDI file: each note on its own channel, release velocity kept, read back the same
        let bytes = lg_core::midi::write(&q);
        let m = lg_core::midi::read(&bytes).unwrap();
        let (_, _, notes) = &m.tracks[0];
        let chans: Vec<u8> = notes.iter().map(|n| n.channel).collect();
        assert_eq!(chans, vec![1, 2, 3]);
        assert!(m.extras[0].release.iter().any(|e| (e.1, e.2, e.3) == (3, 67, 110)));
        assert!(m.extras[0].controls.iter().any(|c| c.kind == 0xB0 && c.channel == 3 && c.number == 74 && c.value == 100));
        assert!(m.extras[0].controls.iter().any(|c| c.kind == 0xE0 && c.channel == 1));
    }

    #[test]
    fn note_meta_only_for_channels_or_release() {
        let mut r = region(vec![Note { channel: 0, pitch: 60, velocity: 90, pos: 3840, len: 480, muted: false }]);
        assert_eq!(note_meta(&r, &r.notes[0].clone()), None);
        r.ext.release.push((0, 0, 60, 20));
        assert_eq!(note_meta(&r, &r.notes[0].clone()), Some((0, 20)));
        let n = Note { channel: 4, ..r.notes[0] };
        assert_eq!(note_meta(&r, &n), Some((4, 0)));
    }

    /// An instrument that writes down the channel-aware calls it gets.
    struct Log(std::sync::Arc<Mutex<Vec<String>>>);
    impl lg_dsp::Plugin for Log {
        fn params(&self) -> &[lg_dsp::Param] {
            &[]
        }
        fn get(&self, _: u32) -> f32 {
            0.0
        }
        fn set(&mut self, _: u32, _: f32) {}
        fn reset(&mut self) {}
    }
    impl lg_dsp::Instrument for Log {
        fn note_on(&mut self, p: u8, _: u8) {
            self.0.lock().unwrap().push(format!("on {p}"));
        }
        fn note_off(&mut self, p: u8) {
            self.0.lock().unwrap().push(format!("off {p}"));
        }
        fn note_on_ch(&mut self, c: u8, p: u8, _: u8) {
            self.0.lock().unwrap().push(format!("on {c}:{p}"));
        }
        fn note_off_ch(&mut self, c: u8, p: u8) {
            self.0.lock().unwrap().push(format!("off {c}:{p}"));
        }
        fn release_velocity_ch(&mut self, c: u8, p: u8, v: u8) {
            self.0.lock().unwrap().push(format!("lift {c}:{p}={v}"));
        }
        fn pitch_bend_ch(&mut self, c: u8, v: i16) {
            self.0.lock().unwrap().push(format!("bend {c}={v}"));
        }
        fn controller_ch(&mut self, c: u8, cc: u8, v: u8) {
            self.0.lock().unwrap().push(format!("cc {c}:{cc}={v}"));
        }
        fn pressure_ch(&mut self, c: u8, v: u8) {
            self.0.lock().unwrap().push(format!("press {c}={v}"));
        }
        fn mpe_zones(&mut self, z: Zones) {
            self.0.lock().unwrap().push(format!("zones {}", z.lower.map_or(0, |l| l.members)));
        }
        fn takes_mpe(&self) -> bool {
            true
        }
        fn render(&mut self, _: &mut [f32], _: &mut [f32]) {}
    }

    #[test]
    fn region_playback_keeps_each_notes_channel_expression_and_lift() {
        let log = std::sync::Arc::new(Mutex::new(Vec::new()));
        let mut e = crate::audio::Engine::new();
        let mut t = crate::audio::PlayTrack { channel: 0, program: 0, notes: vec![(0, 300, 60, 100), (10, 400, 64, 90)], audio: Vec::new(), volume: 1.0, pan: 0.0, mute: false, solo: false, eq: None, instrument: None, instrument_floats: Vec::new(), instrument_state: None, inserts: Vec::new(), sends: Vec::new(), auto_volume: Vec::new(), auto_pan: Vec::new() };
        t.notes.sort_by_key(|n| n.0);
        e.tracks = vec![t];
        e.program_changes();
        e.units[0].instrument = Some(Box::new(Log(log.clone())));
        // the region: notes on member channels 2 and 3, the second with a release velocity
        e.ext.mpe.set_notes(1, &[(0, 0, 300, 60, 1, 0), (0, 10, 400, 64, 2, 33)]);
        // its controllers: an MCM, a bend for channel 2, CC 74 for channel 3
        let mut evs: Vec<(u32, lg_dsp::midifx::Msg)> = lg_dsp::mpe::mcm(0, 15).iter().map(|&(c, cc, v)| (0, lg_dsp::midifx::Msg::Cc { ch: c, num: cc, val: v })).collect();
        evs.push((20, lg_dsp::midifx::Msg::Bend { ch: 1, val: 500 }));
        evs.push((20, lg_dsp::midifx::Msg::Cc { ch: 2, num: 74, val: 99 }));
        e.fx.controls = vec![evs];
        e.playing = true;
        let mut buf = vec![0f32; 2 * 64];
        for _ in 0..200 {
            e.render(&mut buf);
        }
        let got = log.lock().unwrap().clone();
        for want in ["zones 15", "on 1:60", "on 2:64", "bend 1=500", "cc 2:74=99", "off 1:60", "lift 2:64=33", "off 2:64"] {
            assert!(got.iter().any(|g| g == want), "{want} missing from {got:?}");
        }
        assert!(e.ext.mpe.zones(0).is_member(1));
        // the release velocity comes just before its note-off
        let a = got.iter().position(|g| g == "lift 2:64=33").unwrap();
        assert_eq!(got[a + 1], "off 2:64");
    }

    #[test]
    fn zones_round_trip_the_sidecar() {
        let mut e = crate::audio::Engine::new();
        let mut z = Zones::default();
        z.configure(0, 7);
        z.set_range(2, 24.0);
        e.ext.mpe.set_zones(1, z);
        let text = zone_lines(&e);
        let mut f = crate::audio::Engine::new();
        apply_zone_lines(&mut f, &text);
        assert_eq!(f.ext.mpe.zones(1), z);
    }
}
