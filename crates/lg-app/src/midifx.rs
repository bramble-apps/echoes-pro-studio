//! The channel strip's MIDI FX slots (Logic's MIDI plug-ins, lg-dsp midifx): green labels
//! between the EQ display and the instrument slot, in series before the instrument. Click the
//! empty slot for the plug-in menu (the plug-in's window opens), click a label for its window,
//! its left edge bypasses it, right-click for the menu (another plug-in, No Plug-in), drag a
//! label onto another to swap them. The window: bypass, settings (Save Setting As…, saved
//! settings, Recall Default, Copy / Paste), the plug-in's controls and its editors
//! (Arpeggiator grid, Chord Trigger keyboards and Learn, Transposer User scale).
//!
//! The slots live in the project (Track::extra.midi_fx), so edits undo with it. The engine runs
//! each track's chain on the regions' notes and controllers while playing and on keys played
//! live, on the song's tick clock (a free clock when stopped).

#[allow(unused_imports)]
use crate::menuscroll::{PopupFit as _, ResponseFit as _, UiFit as _};
use egui::{pos2, vec2, Align2, Color32, Rect, Sense, Stroke};
use lg_core::regions::MidiFxSlot;
use lg_dsp::midifx::{self, Chain, Ctx, Ev, Msg, Status};

use crate::app::App;
use crate::look;

/// Window state.
#[derive(Default)]
pub struct Ui {
    /// The open window: track, slot.
    pub window: Option<(usize, usize)>,
    /// Chord Trigger Learn: None off, Some(None) waiting for the trigger key, Some(Some(k))
    /// assigning notes to key k.
    learn: Option<Option<u8>>,
    clear_armed: bool,
    clipboard: Option<(String, Vec<f32>)>,
    save_name: Option<String>,
    drag_from: Option<(usize, usize)>,
    /// Scripter's window controls and Script Editor.
    pub script: crate::scripter_ui::Editor,
}

// ---------------------------------------------------------------------------------------------
// the engine side

#[derive(Default)]
pub struct EngineFx {
    pub chains: Vec<Chain>,
    live: Vec<Vec<Msg>>,
    /// Each track's units' status (the windows' lights and dots).
    pub status: Vec<Vec<Status>>,
    /// The regions' controllers, pitch bend, pressure, program changes per track (song tick).
    pub controls: Vec<Vec<(u32, Msg)>>,
    /// Window commands for a unit (track, slot, command).
    pub commands: Vec<(usize, usize, String)>,
    clock: f64,
}

impl EngineFx {
    pub fn active(&self, t: usize) -> bool {
        self.chains.get(t).is_some_and(|c| c.active())
    }

    pub fn set(&mut self, t: usize, slots: &[MidiFxSlot]) -> Vec<Ev> {
        if self.chains.len() <= t {
            self.chains.resize_with(t + 1, Chain::default);
        }
        let s: Vec<(String, Vec<f32>, bool)> = slots.iter().map(|s| (s.name.clone(), s.values.clone(), s.bypass)).collect();
        self.chains[t].set(&s)
    }

    pub fn push_live(&mut self, t: usize, m: Msg) {
        if self.live.len() <= t {
            self.live.resize_with(t + 1, Vec::new);
        }
        self.live[t].push(m);
    }

    pub fn reset_all(&mut self) {
        for c in &mut self.chains {
            c.reset();
        }
        for l in &mut self.live {
            l.clear();
        }
    }
}

/// Sends one event on to a track's instrument.
fn dispatch(e: &mut crate::audio::Engine, t: usize, m: Msg) {
    // (a region's controllers, bends and pressure on their own channel: MPE member channels
    // shape only their own note)
    if let Msg::Cc { ch, .. } | Msg::Bend { ch, .. } | Msg::Pressure { ch, .. } | Msg::PolyAt { ch, .. } = m {
        let before = std::mem::replace(&mut e.live_channel, ch);
        dispatch_on(e, t, m);
        e.live_channel = before;
        return;
    }
    dispatch_on(e, t, m);
}

fn dispatch_on(e: &mut crate::audio::Engine, t: usize, m: Msg) {
    match m {
        Msg::On { pitch, vel, .. } => e.live_note(t, pitch, vel.max(1)),
        Msg::Off { pitch, .. } => e.live_note(t, pitch, 0),
        Msg::Cc { num, val, .. } => e.control_out(t, num, val as u16),
        Msg::Bend { val, .. } => e.control_out(t, 128, (val as i32 + 8192).clamp(0, 16383) as u16),
        Msg::Pressure { val, .. } => e.live_message(t, 0xD0, val, 0),
        Msg::PolyAt { pitch, val, .. } => e.live_message(t, 0xA0, pitch, val),
        Msg::Program { num, .. } => e.live_message(t, 0xC0, num, 0),
        Msg::Param { id, val } => crate::midiparam::apply(e, t, id, val),
    }
}

/// One block for every track's MIDI FX and region controllers: `span` the song ticks when
/// playing (None: stopped or held by a count-in, the free clock runs).
pub fn render(e: &mut crate::audio::Engine, span: Option<(f64, f64)>, tps_block: f64, bpm: f64, audible: &[bool]) {
    let n = e.tracks.len();
    let (from, to, playing) = match span {
        Some((a, b)) => (a, b, true),
        None => {
            let a = e.fx.clock;
            (a, a + tps_block, false)
        }
    };
    e.fx.clock = if playing { to } else { e.fx.clock + tps_block };
    // Scripter's GetTimingInfo: the meter and the cycle
    lg_dsp::scripter::set_transport(lg_dsp::scripter::Transport { meter: (e.beats_per_bar.clamp(1, 64) as u8, 4), cycling: e.cycle_on && e.cycle.is_some_and(|(a, b)| b > a), cycle: e.cycle.map(|(a, b)| (a as f64, b as f64)).unwrap_or((0.0, 0.0)) });
    for t in 0..n {
        let active = e.fx.active(t);
        let mut input: Vec<Ev> = Vec::new();
        if playing && audible.get(t).copied().unwrap_or(true) {
            if active {
                for &(s, end, p, v) in &e.tracks[t].notes {
                    if (s as f64) >= from && (s as f64) < to {
                        input.push(Ev::new(s as f64, Msg::On { ch: 0, pitch: p, vel: v }));
                    }
                    if (end as f64) >= from && (end as f64) < to {
                        input.push(Ev::new(end as f64, Msg::Off { ch: 0, pitch: p }));
                    }
                }
            }
            if let Some(cs) = e.fx.controls.get(t) {
                for &(at, m) in cs {
                    if (at as f64) >= from && (at as f64) < to {
                        input.push(Ev::new(at as f64, m));
                    }
                }
            }
        }
        if !active {
            for ev in input {
                dispatch(e, t, ev.msg);
            }
            if let Some(l) = e.fx.live.get_mut(t) {
                l.clear();
            }
            continue;
        }
        if let Some(l) = e.fx.live.get_mut(t) {
            input.extend(l.drain(..).map(|m| Ev::new(from, m)));
        }
        input.sort_by(|a, b| a.tick.total_cmp(&b.tick));
        // window commands (Clear, Play)
        let cmds: Vec<(usize, String)> = e.fx.commands.iter().filter(|c| c.0 == t).map(|c| (c.1, c.2.clone())).collect();
        e.fx.commands.retain(|c| c.0 != t);
        let ctx = Ctx { from, to, bpm, playing };
        let out = {
            let chain = &mut e.fx.chains[t];
            for (k, c) in cmds {
                if let Some(u) = chain.units.get_mut(k) {
                    u.1.command(&c);
                }
            }
            chain.process(input, &ctx)
        };
        // (Internal MIDI In ▸ MIDI to Track: what passed a "Record MIDI to Track Here" slot)
        for ev in e.fx.chains[t].take_taps() {
            e.imidi.tap(t, crate::intmidi::Tap::MidiToTrack, ev.msg, ev.tick);
        }
        for ev in out {
            dispatch(e, t, ev.msg);
        }
        let st: Vec<Status> = e.fx.chains[t].units.iter().map(|u| u.1.status()).collect();
        if e.fx.status.len() <= t {
            e.fx.status.resize_with(t + 1, Vec::new);
        }
        e.fx.status[t] = st;
    }
}

/// Region events as the engine plays them: song tick, message (looped regions repeat them).
pub fn region_controls(tr: &lg_core::Track, song_end: u32) -> Vec<(u32, Msg)> {
    region_controls_with(tr, song_end, [false; 6])
}

/// `region_controls` with Project Settings ▸ MIDI ▸ Clip Length: at each region's end, the
/// ticked resets for the kinds the region holds (aftertouch, pitch bend, CC 1, 2, 4, 11).
pub fn region_controls_with(tr: &lg_core::Track, song_end: u32, clip: [bool; 6]) -> Vec<(u32, Msg)> {
    let mut out = Vec::new();
    for r in tr.regions.iter().filter(|r| !r.muted && r.audio.is_none()) {
        let mut until = if r.props.looped { tr.regions.iter().map(|o| o.start).filter(|&s| s >= r.start + r.length).min().unwrap_or(song_end) } else { r.start + r.length };
        if r.props.looped && r.props.loop_to > r.start + r.length {
            until = until.min(r.props.loop_to);
        }
        let mut off = 0u32;
        // (Smart Quantize: the events move with their note groups, lg-core regparams)
        let sq = lg_core::regparams::smart_control_offsets(&r.props, &r.notes, r.start, &r.ext.events);
        loop {
            for (ci, c) in r.ext.events.iter().enumerate() {
                if c.pos >= r.length {
                    continue;
                }
                let at = (r.start as i64 + off as i64 + c.pos as i64 + sq[ci]).max(0) as u32;
                if at >= until {
                    continue;
                }
                let ch = c.channel;
                let m = match c.kind & 0xF0 {
                    0xB0 => Msg::Cc { ch, num: c.number, val: c.value },
                    0xE0 => Msg::Bend { ch, val: lg_core::regions::bend_value(c) },
                    0xD0 => Msg::Pressure { ch, val: c.number },
                    0xA0 => Msg::PolyAt { ch, pitch: c.number, val: c.value },
                    0xC0 => {
                        // (a bank set in the Event List's Num column: bank select first, as
                        // controller 32 — Logic's default)
                        if let Some(b) = crate::roll8::bank_of(c) {
                            out.push((at, Msg::Cc { ch, num: crate::roll8::BANK_SELECT_CC, val: b }));
                        }
                        Msg::Program { ch, num: c.number }
                    }
                    _ => continue,
                };
                out.push((at, m));
            }
            off += r.length.max(1);
            if !r.props.looped || r.start + off >= until {
                break;
            }
        }
        // (Clip Length: a kind the region holds is reset where it ends)
        let has = |f: &dyn Fn(&lg_core::events::Control) -> bool| r.ext.events.iter().any(|c| c.pos < r.length && f(c));
        let ch = r.ext.events.first().map_or(0, |c| c.channel);
        let end = until.min(song_end).max(r.start);
        let resets: [(bool, Msg); 6] = [
            (has(&|c| c.kind & 0xF0 == 0xD0), Msg::Pressure { ch, val: 0 }),
            (has(&|c| c.kind & 0xF0 == 0xE0), Msg::Bend { ch, val: 0 }),
            (has(&|c| c.kind & 0xF0 == 0xB0 && c.number == 1), Msg::Cc { ch, num: 1, val: 0 }),
            (has(&|c| c.kind & 0xF0 == 0xB0 && c.number == 2), Msg::Cc { ch, num: 2, val: 0 }),
            (has(&|c| c.kind & 0xF0 == 0xB0 && c.number == 4), Msg::Cc { ch, num: 4, val: 0 }),
            (has(&|c| c.kind & 0xF0 == 0xB0 && c.number == 11), Msg::Cc { ch, num: 11, val: 127 }),
        ];
        for (k, (present, m)) in resets.into_iter().enumerate() {
            if clip[k] && present {
                out.push((end, m));
            }
        }
    }
    // (stable: a bank select stays just before its program change)
    out.sort_by_key(|x| x.0);
    out
}

/// The tracks' MIDI FX chains and region controllers into the engine (load_engine).
pub fn to_engine(app: &App, e: &mut crate::audio::Engine) {
    let Some(p) = &app.project else { return };
    let song_end = p.tracks.iter().flat_map(|t| t.regions.iter().map(|r| r.start + r.length)).max().unwrap_or(0).max(64 * app.bar_ticks());
    let clip = crate::projsettings::clip_length(&app.proj);
    e.fx.controls = p.tracks.iter().map(|t| region_controls_with(t, song_end, clip)).collect();
    let n = p.tracks.len();
    let mut offs = Vec::new();
    for (i, t) in p.tracks.iter().enumerate() {
        for ev in e.fx.set(i, &t.extra.midi_fx) {
            offs.push((i, ev.msg));
        }
    }
    e.fx.chains.truncate(n);
    for (i, m) in offs {
        dispatch(e, i, m);
    }
}

/// A slot's values changed in the window: the engine's unit reloads (no rebuild).
fn push_slots(app: &App, t: usize) {
    let Some(slots) = app.project.as_ref().and_then(|p| p.tracks.get(t)).map(|tr| tr.extra.midi_fx.clone()) else { return };
    let mut e = app.engine.lock().unwrap_or_else(|e| e.into_inner());
    let offs = e.fx.set(t, &slots);
    for ev in offs {
        dispatch(&mut e, t, ev.msg);
    }
}

fn slots(app: &App, t: usize) -> Vec<MidiFxSlot> {
    app.project.as_ref().and_then(|p| p.tracks.get(t)).map(|tr| tr.extra.midi_fx.clone()).unwrap_or_default()
}

fn edit(app: &mut App, t: usize, what: &str, f: impl FnOnce(&mut Vec<MidiFxSlot>)) {
    if !what.is_empty() {
        app.checkpoint(what);
    }
    if let Some(tr) = app.project.as_mut().and_then(|p| p.tracks.get_mut(t)) {
        f(&mut tr.extra.midi_fx);
    }
    app.dirty = true;
    push_slots(app, t);
}

/// Edits a track's MIDI plug-in slots as one undo step (the Play Surface's Arpeggiator button).
pub fn edit_slots(app: &mut App, t: usize, what: &str, f: impl FnOnce(&mut Vec<MidiFxSlot>)) {
    edit(app, t, what, f);
}

/// Slot `k` of track `t` was removed: the Record MIDI to Track Here marker stays in place.
fn unmark(app: &mut App, t: usize, k: usize) {
    if let Some(tr) = app.project.as_mut().and_then(|p| p.tracks.get_mut(t)) {
        tr.extra.midi_rec_here = crate::midirec::after_remove(tr.extra.midi_rec_here, k);
    }
}

/// A new slot with the plug-in's default settings.
pub fn slot(name: &str) -> MidiFxSlot {
    new_slot(name)
}

fn new_slot(name: &str) -> MidiFxSlot {
    MidiFxSlot { name: name.to_string(), values: midifx::defaults(name), bypass: false }
}

// ---------------------------------------------------------------------------------------------
// the channel strip

const GREEN: Color32 = Color32::from_rgb(0x3d, 0x9a, 0x4a);

fn plugin_menu(ui: &mut egui::Ui, current: Option<&str>) -> Option<Option<String>> {
    let mut pick = None;
    ui.set_min_width(180.0);
    if current.is_some() && ui.button("No Plug-in").clicked() {
        pick = Some(None);
        ui.close();
    }
    if current.is_some() {
        ui.separator();
    }
    for n in midifx::NAMES {
        if ui.add(egui::Button::selectable(current == Some(n), n)).clicked() {
            pick = Some(Some(n.to_string()));
            ui.close();
        }
    }
    // (the tracks taking this one under Internal MIDI In ▸ MIDI to Track hear what reaches it)
    ui.separator();
    if ui.add(egui::Button::selectable(current == Some(midifx::RECORD_HERE), midifx::RECORD_HERE)).clicked() {
        pick = Some(Some(midifx::RECORD_HERE.to_string()));
        ui.close();
    }
    pick
}

/// Draws the MIDI FX slots from `y` in strip rect `r` for track `t`; returns the y after them.
pub fn strip_slots(app: &mut App, ui: &mut egui::Ui, p: &egui::Painter, r: Rect, mut y: f32, t: usize) -> f32 {
    let list = slots(app, t);
    let id = ui.scope_id().with(("midifx", t));
    let rect_at = |y: f32| Rect::from_min_size(pos2(r.min.x + 8.0, y), vec2(r.width() - 16.0, 20.0));
    let mut drop_on: Option<usize> = None;
    for (k, s) in list.iter().enumerate() {
        let sr = rect_at(y);
        let fill = if s.bypass { GREEN.gamma_multiply(0.35) } else { GREEN };
        p.rect_filled(sr, 4.0, fill);
        p.with_clip_rect(sr.shrink(2.0)).text(sr.center() + vec2(4.0, 0.0), Align2::CENTER_CENTER, &s.name, look::regular(11.0), if s.bypass { look::text_dim() } else { Color32::WHITE });
        let resp = ui.interact(sr, id.with(k), Sense::click_and_drag());
        let byp = Rect::from_min_size(sr.min, vec2(16.0, sr.height()));
        if resp.hovered() {
            // the bypass button at the label's left
            crate::glyphs::paint(&p, byp, crate::glyphs::ph::POWER, 11.0, Color32::WHITE);
        }
        if resp.drag_started() {
            app.mfx.drag_from = Some((t, k));
        }
        if app.mfx.drag_from.is_some_and(|d| d.0 == t && d.1 != k) && ui.input(|i| i.pointer.hover_pos()).is_some_and(|h| sr.contains(h)) {
            p.rect_stroke(sr, 4.0, Stroke::new(1.5, Color32::WHITE), egui::StrokeKind::Inside);
            if ui.input(|i| i.pointer.any_released()) {
                drop_on = Some(k);
            }
        }
        if resp.clicked() {
            if resp.interact_pointer_pos().is_some_and(|pp| byp.contains(pp)) {
                edit(app, t, if s.bypass { "Turn On MIDI Plug-in" } else { "Bypass MIDI Plug-in" }, |v| v[k].bypass = !v[k].bypass);
            } else if s.name != midifx::RECORD_HERE {
                // (Record MIDI to Track Here has no window)
                app.mfx.window = Some((t, k));
            }
        }
        let name = s.name.clone();
        // the arrows near the slot's right edge: the plug-in pop-up with Record MIDI to Track Here
        let arr = Rect::from_min_max(pos2(sr.max.x - 14.0, sr.min.y), sr.max);
        let aresp = ui.interact(arr, id.with(("mfx-arrows", k)), Sense::click());
        if resp.hovered() || aresp.hovered() {
            crate::glyphs::paint(&p, arr, crate::glyphs::ph::CARET_UP_DOWN, 10.0, Color32::WHITE);
        }
        if crate::midirec::marker(app, t) == Some(k) {
            crate::midirec::paint(&p, sr);
        }
        egui::Popup::menu(&aresp).show_fit(|ui| {
            if let Some(pick) = plugin_menu(ui, Some(&name)) {
                match pick {
                    None => {
                        edit(app, t, "Remove MIDI Plug-in", |v| {
                            v.remove(k);
                        });
                        unmark(app, t, k);
                    }
                    Some(n) => edit(app, t, "Insert MIDI Plug-in", |v| v[k] = new_slot(&n)),
                }
            }
            ui.separator();
            if ui.button(crate::midirec::ITEM).clicked() {
                crate::midirec::pick(app, t, k);
                ui.close();
            }
        });
        egui::Popup::context_menu(&resp).show_fit(|ui| {
            if let Some(pick) = plugin_menu(ui, Some(&name)) {
                match pick {
                    None => {
                        edit(app, t, "Remove MIDI Plug-in", |v| {
                            v.remove(k);
                        });
                        unmark(app, t, k);
                        if app.mfx.window.is_some_and(|w| w.0 == t) {
                            app.mfx.window = None;
                        }
                    }
                    Some(n) => {
                        edit(app, t, "Insert MIDI Plug-in", |v| v[k] = new_slot(&n));
                        if n != midifx::RECORD_HERE {
                            app.mfx.window = Some((t, k));
                        }
                    }
                }
            }
            ui.separator();
            if ui.button(crate::midirec::ITEM).clicked() {
                crate::midirec::pick(app, t, k);
                ui.close();
            }
            // a green line inserts another without opening its window
            ui.menu_button_fit("Insert Below", |ui| {
                if let Some(Some(n)) = plugin_menu(ui, None) {
                    edit(app, t, "Insert MIDI Plug-in", |v| v.insert(k + 1, new_slot(&n)));
                }
            });
        });
        resp.on_hover_text(format!("{name} (click: window; left edge: bypass; right-click: plug-ins; drag onto another to swap)"));
        // hovering just above or below the slot shows a green line; clicking it inserts a
        // MIDI plug-in there
        if app.mfx.drag_from.is_none() {
            for (j, (ly, at)) in [(sr.min.y - 1.0, k), (sr.max.y + 1.0, k + 1)].into_iter().enumerate() {
                let lr = Rect::from_center_size(pos2(sr.center().x, ly), vec2(sr.width(), 5.0));
                let lresp = ui.interact(lr, id.with(("mfx-line", k, j)), Sense::click());
                if lresp.hovered() || egui::Popup::is_id_open(ui.ctx(), egui::Popup::default_response_id(&lresp)) {
                    p.line_segment([pos2(sr.min.x, ly), pos2(sr.max.x, ly)], Stroke::new(2.0, Color32::from_rgb(0x4c, 0xd9, 0x64)));
                }
                egui::Popup::menu(&lresp).show_fit(|ui| {
                    if let Some(Some(n)) = plugin_menu(ui, None) {
                        edit(app, t, "Insert MIDI Plug-in", |v| v.insert(at.min(v.len()), new_slot(&n)));
                    }
                });
            }
        }
        y += 22.0;
    }
    if let (Some(k), Some((_, from))) = (drop_on, app.mfx.drag_from) {
        edit(app, t, "Move MIDI Plug-in", |v| {
            if from < v.len() && k < v.len() {
                // onto the top label: moves down below it; the bottom: moves up; between: swap
                if k == 0 || k + 1 == v.len() {
                    let s = v.remove(from);
                    v.insert(k, s);
                } else {
                    v.swap(from, k);
                }
            }
        });
        app.mfx.drag_from = None;
    }
    if ui.input(|i| i.pointer.any_released()) {
        app.mfx.drag_from = None;
    }
    if list.len() < 8 {
        let er = rect_at(y);
        p.rect_filled(er, 4.0, look::group_bg());
        p.with_clip_rect(er.shrink(2.0)).text(er.center(), Align2::CENTER_CENTER, "MIDI FX", look::regular(11.0), look::text_dim());
        let resp = ui.interact(er, id.with("empty"), Sense::click());
        egui::Popup::menu(&resp).show_fit(|ui| {
            if let Some(Some(n)) = plugin_menu(ui, None) {
                let k = list.len();
                edit(app, t, "Insert MIDI Plug-in", |v| v.push(new_slot(&n)));
                if n != midifx::RECORD_HERE {
                    app.mfx.window = Some((t, k));
                }
            }
        });
        y += 22.0;
    }
    y
}

// ---------------------------------------------------------------------------------------------
// settings files

fn settings_files(name: &str) -> Vec<(String, std::path::PathBuf)> {
    crate::pluginwin::saved_settings(&format!("MIDI {name}"))
}

fn save_setting(name: &str, file: &str, values: &[f32]) -> bool {
    let Some(dir) = crate::pluginwin::settings_dir(&format!("MIDI {name}")) else { return false };
    if std::fs::create_dir_all(&dir).is_err() {
        return false;
    }
    let body: String = values.iter().enumerate().map(|(i, v)| format!("{i} {v}\n")).collect();
    std::fs::write(dir.join(format!("{}.txt", file.replace('/', "-"))), body).is_ok()
}

fn load_setting(name: &str, path: &std::path::Path) -> Option<Vec<f32>> {
    let t = std::fs::read_to_string(path).ok()?;
    // Scripter's script follows its parameters: the setting's own length
    let grows = name == "Scripter";
    let mut v = if grows { vec![0.0; midifx::data_at(name)] } else { midifx::defaults(name) };
    for l in t.lines() {
        let mut w = l.split_whitespace();
        let (Some(i), Some(x)) = (w.next().and_then(|x| x.parse::<usize>().ok()), w.next().and_then(|x| x.parse::<f32>().ok())) else { continue };
        if grows && i >= v.len() && i < 1 << 20 {
            v.resize(i + 1, 0.0);
        }
        if i < v.len() {
            v[i] = x;
        }
    }
    Some(v)
}

// ---------------------------------------------------------------------------------------------
// the window

fn is_black(k: u8) -> bool {
    matches!(k % 12, 1 | 3 | 6 | 8 | 10)
}

/// A keyboard from `lo` to `hi`: white keys in a row, black ones on top; `lit` keys filled,
/// `dots` keys marked; returns the key clicked.
pub(crate) fn keyboard(ui: &mut egui::Ui, rect: Rect, lo: u8, hi: u8, lit: &[u8], dots: &[u8], range: Option<(u8, u8)>, salt: &str) -> Option<u8> {
    let p = ui.painter_at(rect);
    let whites: Vec<u8> = (lo..=hi).filter(|k| !is_black(*k)).collect();
    let w = rect.width() / whites.len().max(1) as f32;
    let mut key_rects: Vec<(u8, Rect)> = Vec::new();
    for (i, &k) in whites.iter().enumerate() {
        let kr = Rect::from_min_size(pos2(rect.min.x + i as f32 * w, rect.min.y), vec2(w - 1.0, rect.height()));
        let inr = range.is_some_and(|(a, b)| k >= a.min(b) && k <= a.max(b));
        let fill = if lit.contains(&k) { look::accent() } else if inr { Color32::from_rgb(0xc8, 0xdc, 0xf5) } else { Color32::from_gray(0xee) };
        p.rect_filled(kr, 2.0, fill);
        if dots.contains(&k) {
            p.circle_filled(pos2(kr.center().x, kr.max.y - 8.0), 3.0, Color32::from_rgb(0x2a, 0x6c, 0xd6));
        }
        if k % 12 == 0 {
            p.text(pos2(kr.center().x, kr.max.y - 18.0), Align2::CENTER_CENTER, midifx::note_name(k), look::regular(8.5), Color32::DARK_GRAY);
        }
        key_rects.push((k, kr));
    }
    for (i, &k) in whites.iter().enumerate() {
        let b = k + 1;
        if b <= hi && is_black(b) {
            let x = rect.min.x + (i as f32 + 1.0) * w - w * 0.3;
            let kr = Rect::from_min_size(pos2(x, rect.min.y), vec2(w * 0.6, rect.height() * 0.6));
            let inr = range.is_some_and(|(a, c)| b >= a.min(c) && b <= a.max(c));
            p.rect_filled(kr, 2.0, if lit.contains(&b) { look::accent() } else if inr { Color32::from_rgb(0x3a, 0x5a, 0x8a) } else { Color32::from_gray(0x22) });
            if dots.contains(&b) {
                p.circle_filled(pos2(kr.center().x, kr.max.y - 6.0), 2.5, Color32::from_rgb(0x7a, 0xb4, 0xff));
            }
            key_rects.insert(0, (b, kr));
        }
    }
    let resp = ui.interact(rect, ui.scope_id().with(salt), Sense::click());
    if resp.clicked() {
        let pp = resp.interact_pointer_pos()?;
        return key_rects.iter().find(|(_, r)| r.contains(pp)).map(|(k, _)| *k);
    }
    None
}

/// LG_MIDIFX="Arpeggiator,Transposer" (checks): those plug-ins into track 1's MIDI FX slots
/// once, the first one's window open.
fn env_hook(app: &mut App) {
    static ONCE: std::sync::Once = std::sync::Once::new();
    if app.project.is_none() {
        return;
    }
    ONCE.call_once(|| {
        let Ok(list) = std::env::var("LG_MIDIFX") else { return };
        for n in list.split(',').map(str::trim).filter(|n| midifx::NAMES.contains(n)) {
            edit(app, 0, "", |v| v.push(new_slot(n)));
        }
        if !slots(app, 0).is_empty() {
            app.mfx.window = Some((0, 0));
        }
        // LG_SCRIPTER_PRESET="Tutorial Script 7…" loads a bundled script; LG_SCRIPT_EDITOR=1 opens the editor
        if slots(app, 0).first().is_some_and(|s| s.name == "Scripter") {
            if let Ok(n) = std::env::var("LG_SCRIPTER_PRESET") {
                if let Some((_, src)) = lg_dsp::scripter::TUTORIALS.iter().chain(lg_dsp::scripter::FACTORY.iter()).find(|x| x.0.starts_with(n.as_str())) {
                    edit(app, 0, "", |v| v[0].values = lg_dsp::scripter::load_script(src));
                }
            }
            if std::env::var_os("LG_SCRIPT_EDITOR").is_some() {
                app.mfx.script.open = Some((0, 0));
            }
        }
    });
}

pub fn window(app: &mut App, ctx: &egui::Context) {
    env_hook(app);
    script_editor(app, ctx);
    let Some((t, k)) = app.mfx.window else { return };
    let Some(slot) = slots(app, t).get(k).cloned() else {
        app.mfx.window = None;
        return;
    };
    let track = app.project.as_ref().and_then(|p| p.tracks.get(t)).map(|tr| tr.name.clone()).unwrap_or_default();
    let (status, playing) = app.engine.lock().ok().map(|e| (e.fx.status.get(t).and_then(|s| s.get(k).cloned()).unwrap_or_default(), e.playing)).unwrap_or_default();
    let params = midifx::params(&slot.name);
    let mut values = slot.values.clone();
    let need = midifx::data_at(&slot.name) + midifx::data_len(&slot.name);
    if values.len() < need {
        values.resize(need, 0.0);
    }
    let mut script_out = crate::scripter_ui::Out::default();
    let mut open = true;
    let mut changed: Option<(&'static str, bool)> = None;
    let mut new_values: Option<Vec<f32>> = None;
    let mut bypass_toggle = false;
    let mut cmd: Option<&'static str> = None;
    egui::Window::new(format!("{track} — {}", slot.name)).id(egui::Id::unique(("midifx-window", t, k))).open(&mut open).collapsible(false).resizable(true).default_size(vec2(600.0, 560.0)).show(ctx, |ui| {
        // the header: bypass, the setting pop-up, copy / paste
        ui.horizontal(|ui| {
            if ui.add(egui::Button::selectable(!slot.bypass, if slot.bypass { "Bypassed" } else { "On" })).on_hover_text("Bypass (keeps the settings)").clicked() {
                bypass_toggle = true;
            }
            ui.menu_button_fit("Setting ▾", |ui| {
                ui.set_min_width(200.0);
                if ui.button("Recall Default").clicked() {
                    new_values = Some(midifx::defaults(&slot.name));
                    ui.close();
                }
                if ui.button("Save Setting As…").clicked() {
                    app.mfx.save_name = Some(String::new());
                    ui.close();
                }
                if slot.name == "Scripter" {
                    ui.separator();
                    if let Some(v) = crate::scripter_ui::preset_menu(ui) {
                        new_values = Some(v);
                        ui.close();
                    }
                }
                let files = settings_files(&slot.name);
                if !files.is_empty() {
                    ui.separator();
                }
                for (n, path) in files {
                    if ui.button(&n).clicked() {
                        new_values = load_setting(&slot.name, &path);
                        ui.close();
                    }
                }
            });
            if ui.button("Copy").on_hover_text("Copy the settings").clicked() {
                app.mfx.clipboard = Some((slot.name.clone(), values.clone()));
            }
            let can_paste = app.mfx.clipboard.as_ref().is_some_and(|c| c.0 == slot.name);
            if ui.add_enabled(can_paste, egui::Button::new("Paste")).clicked() {
                new_values = app.mfx.clipboard.as_ref().map(|c| c.1.clone());
            }
            if let Some(name) = app.mfx.save_name.as_mut() {
                let te = ui.add(egui::TextEdit::singleline(name).hint_text("Setting name").desired_width(140.0));
                crate::widgets::focus_once(ui, &te);
                if te.lost_focus() {
                    let n = name.trim().to_string();
                    if ui.input(|i| i.key_pressed(egui::Key::Enter)) && !n.is_empty() {
                        save_setting(&slot.name, &n, &values);
                    }
                    app.mfx.save_name = None;
                }
            }
        });
        ui.separator();
        match slot.name.as_str() {
            "Arpeggiator" => arp_editor(ui, &mut values, &status, playing, &mut changed, &mut cmd),
            "Chord Trigger" => chord_editor(app, ui, t, &mut values, &status, &mut changed),
            "Transposer" => {
                ui.label("User scale (Scale: User): keys on are in the scale");
                let (r, _) = ui.allocate_exact_size(vec2(ui.available_width().min(360.0), 60.0), Sense::hover());
                let dots: Vec<u8> = (0..12u8).filter(|i| values[3 + *i as usize] >= 0.5).map(|i| 60 + i).collect();
                if let Some(key) = keyboard(ui, r, 60, 71, &dots, &[], None, "user-scale") {
                    let i = 3 + (key - 60) as usize;
                    values[i] = if values[i] >= 0.5 { 0.0 } else { 1.0 };
                    changed = Some(("Change User Scale", true));
                }
            }
            "Modulator" => {
                crate::midifxviz::modulator(ui, &mut values, status.lfo, status.env, &mut changed);
                ctx.request_repaint();
            }
            "Modifier" => modifier_learn(ui, &mut values, &status, &mut changed, &mut cmd),
            "Note Repeater" => crate::midifxviz::note_repeater(ui, &values),
            "Randomizer" => crate::midifxviz::randomizer(ui, &values),
            "Scripter" => {
                script_out = crate::scripter_ui::body(&mut app.mfx.script, ui, t, k, &mut values, status.script.as_deref());
                if let Some(c) = script_out.changed.take() {
                    changed = Some(c);
                }
            }
            _ => {}
        }
        ui.separator();
        // Velocity Processor: Note Range Min / Max behind the disclosure arrow at the lower left
        let vp = slot.name == "Velocity Processor";
        let note_range = |id: u32| id == midifx::vel::NOTE_MIN || id == midifx::vel::NOTE_MAX;
        // the Arpeggiator's Advanced area: Pattern, Options, Keyboard, Controller buttons, each opening its own parameters
        let adv_id = egui::Id::new("arp-adv-group");
        let mut group = ui.ctx().data(|d| d.get_temp::<u8>(adv_id)).unwrap_or(0);
        if slot.name == "Arpeggiator" {
            ui.horizontal(|ui| {
                ui.label("Advanced");
                for (i, n) in ARP_GROUPS.iter().enumerate() {
                    if ui.add(egui::Button::selectable(group as usize == i, *n)).clicked() {
                        group = i as u8;
                    }
                }
            });
            ui.ctx().data_mut(|d| d.insert_temp(adv_id, group));
        }
        let shown: Vec<lg_dsp::Param> = params.iter().filter(|p| !(slot.name == "Arpeggiator" && (p.id <= arp_header_max() || arp_group_of(p.id) != group as usize)) && !(vp && note_range(p.id))).cloned().collect();
        let vals: Vec<f32> = shown.iter().map(|p| values[p.id as usize]).collect();
        let texts = vec![None; shown.len()];
        // (Velocity Processor: rows without the scroll area, so the Note Range disclosure follows them)
        let set = if vp { crate::pluginwin::control_rows(ui, &shown, &vals, &texts, &format!("mfx-{t}-{k}")) } else { crate::pluginwin::controls(ui, &shown, &vals, &texts, &format!("mfx-{t}-{k}")) };
        for (id, v) in set {
            if let Some(x) = values.get_mut(id as usize) {
                *x = v;
            }
            changed = Some(("Change MIDI Plug-in Parameter", false));
        }
        if vp {
            vp_note_range(ui, &params, &mut values, &status, t, k, &mut changed);
        }
        crate::midiparam::row(app, ui, t, k, &slot.name, &values);
    });
    if !open {
        app.mfx.window = None;
        app.mfx.learn = None;
        crate::midiparam::cancel();
    }
    if bypass_toggle {
        edit(app, t, "Bypass MIDI Plug-in", |v| v[k].bypass = !v[k].bypass);
    }
    apply_script(app, t, k, std::mem::take(&mut script_out));
    if let Some(v) = new_values {
        edit(app, t, "Load MIDI Plug-in Setting", |s| s[k].values = v);
    } else if let Some((what, step)) = changed {
        // a drag is one undo step: a checkpoint when it starts
        let dragging = ctx.input(|i| i.pointer.any_down());
        let first = !ctx.data(|d| d.get_temp::<bool>(egui::Id::unique("mfx-dragging")).unwrap_or(false));
        let what = if step || first { what } else { "" };
        ctx.data_mut(|d| d.insert_temp(egui::Id::unique("mfx-dragging"), dragging));
        edit(app, t, what, |s| s[k].values = values);
    } else if !ctx.input(|i| i.pointer.any_down()) {
        ctx.data_mut(|d| d.insert_temp(egui::Id::unique("mfx-dragging"), false));
    }
    if let Some(c) = cmd {
        app.engine.lock().unwrap_or_else(|e| e.into_inner()).fx.commands.push((t, k, c.to_string()));
    }
    if status.step.is_some() || !status.output.is_empty() {
        ctx.request_repaint();
    }
}

/// Scripter's Script Editor (scripter_ui.rs), open beside its window or alone.
fn script_editor(app: &mut App, ctx: &egui::Context) {
    let Some((t, k)) = app.mfx.script.open else { return };
    let Some(slot) = slots(app, t).get(k).cloned().filter(|s| s.name == "Scripter") else {
        app.mfx.script.open = None;
        return;
    };
    let track = app.project.as_ref().and_then(|p| p.tracks.get(t)).map(|tr| tr.name.clone()).unwrap_or_default();
    let view = app.engine.lock().ok().and_then(|e| e.fx.status.get(t).and_then(|s| s.get(k)).and_then(|s| s.script.clone()));
    let out = crate::scripter_ui::editor(&mut app.mfx.script, ctx, &track, t, k, &slot.values, view.as_deref());
    apply_script(app, t, k, out);
    if view.is_some() {
        ctx.request_repaint_after(std::time::Duration::from_millis(100));
    }
}

fn apply_script(app: &mut App, t: usize, k: usize, out: crate::scripter_ui::Out) {
    if let Some((what, v)) = out.new_values {
        edit(app, t, what, |s| {
            if let Some(x) = s.get_mut(k) {
                x.values = v;
            }
        });
    }
    if !out.commands.is_empty() {
        let mut e = app.engine.lock().unwrap_or_else(|e| e.into_inner());
        for c in out.commands {
            e.fx.commands.push((t, k, c));
        }
    }
}

/// Velocity Processor's lower left: the disclosure arrow showing Note Range Min and Max, and
/// Range Learn (play a low key, then a high key: they become Min and Max, and the checkbox
/// clears itself).
fn vp_note_range(ui: &mut egui::Ui, params: &[lg_dsp::Param], values: &mut [f32], st: &Status, t: usize, k: usize, changed: &mut Option<(&'static str, bool)>) {
    use midifx::vel::{NOTE_MAX, NOTE_MIN};
    let open_key = egui::Id::new(("vp-range-open", t, k));
    let learn_key = egui::Id::new(("vp-range-learn", t, k));
    let mut open = ui.data(|d| d.get_temp::<bool>(open_key)).unwrap_or(false);
    ui.horizontal(|ui| {
        let (r, resp) = ui.allocate_exact_size(vec2(14.0, 14.0), Sense::click());
        crate::glyphs::paint(ui.painter(), r, if open { crate::glyphs::ph_fill::CARET_DOWN } else { crate::glyphs::ph_fill::CARET_RIGHT }, 11.0, look::text());
        if resp.clicked() {
            open = !open;
        }
        ui.label(egui::RichText::new("Note Range").color(look::text_dim()));
    });
    ui.data_mut(|d| d.insert_temp(open_key, open));
    if !open {
        ui.data_mut(|d| d.remove::<(bool, Option<u8>, u32)>(learn_key));
        return;
    }
    let (mut learning, mut held, mut seen) = ui.data(|d| d.get_temp::<(bool, Option<u8>, u32)>(learn_key)).unwrap_or((false, None, st.cycle));
    if ui.checkbox(&mut learning, "Range Learn").changed() {
        held = None;
        seen = st.cycle;
    }
    if learning && st.cycle != seen {
        seen = st.cycle;
        if let Some(&key) = st.input.last() {
            if let Some((lo, hi)) = midifx::range_learn(&mut held, key) {
                values[NOTE_MIN as usize] = lo as f32;
                values[NOTE_MAX as usize] = hi as f32;
                *changed = Some(("Range Learn", true));
                learning = false;
            }
        }
    }
    if learning {
        ui.label(egui::RichText::new(if held.is_some() { "Play the high key" } else { "Play the low key" }).color(look::text_dim()));
        ui.ctx().request_repaint_after(std::time::Duration::from_millis(50));
    }
    ui.data_mut(|d| d.insert_temp(learn_key, (learning, held, seen)));
    let shown: Vec<lg_dsp::Param> = params.iter().filter(|p| p.id == NOTE_MIN || p.id == NOTE_MAX).cloned().collect();
    let vals: Vec<f32> = shown.iter().map(|p| values[p.id as usize]).collect();
    let texts = vec![None; shown.len()];
    for (id, v) in crate::pluginwin::control_rows(ui, &shown, &vals, &texts, &format!("vp-range-{t}-{k}")) {
        if let Some(x) = values.get_mut(id as usize) {
            *x = v;
        }
        *changed = Some(("Change MIDI Plug-in Parameter", false));
    }
}

/// Modifier's Learn for the Input Event and Re-Assign To menus: the next controller event
/// (controller, aftertouch or pitch bend) coming in is chosen. Gives up after 20 seconds.
fn modifier_learn(ui: &mut egui::Ui, v: &mut [f32], st: &midifx::Status, changed: &mut Option<(&'static str, bool)>, cmd: &mut Option<&'static str>) {
    let lk = egui::Id::new("modifier-learn");
    let now = ui.input(|i| i.time);
    let mut learning: Option<(usize, f64)> = ui.data(|d| d.get_temp::<Option<(usize, f64)>>(lk)).flatten();
    if let Some((which, t0)) = learning {
        if let Some((_, idx)) = st.learned.filter(|l| l.0 == which).filter(|_| now - t0 > 0.2) {
            if let Some(x) = v.get_mut(which) {
                *x = idx as f32;
            }
            *changed = Some(("Modifier Learn", true));
            learning = None;
        } else if midifx::arp::learn_expired(t0, now) {
            *cmd = Some("Stop Learn");
            learning = None;
        } else {
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(500));
        }
    }
    ui.horizontal(|ui| {
        for (which, label, command) in [(1usize, "Input Event", "Learn Input Event"), (2, "Re-Assign To", "Learn Re-Assign To")] {
            let this = learning.map(|l| l.0) == Some(which);
            let text = if this { "Move a controller\u{2026}".to_string() } else { format!("Learn {label}") };
            if ui.add(egui::Button::selectable(this, text)).on_hover_text("Move a controller, press aftertouch or bend: that event is chosen (ends after 20 s)").clicked() {
                if this {
                    *cmd = Some("Stop Learn");
                    learning = None;
                } else {
                    *cmd = Some(command);
                    learning = Some((which, now));
                }
            }
        }
    });
    ui.data_mut(|d| d.insert_temp(lk, learning));
}

/// The Arpeggiator's Advanced area groups.
const ARP_GROUPS: [&str; 4] = ["Pattern", "Options", "Keyboard", "Controller"];

/// Which Advanced group a parameter belongs to.
fn arp_group_of(id: u32) -> usize {
    use midifx::arp::*;
    match id {
        PATTERN | GRID_LEN | CYCLE | SNAP => 0,
        ROOT | SCALE | SPLIT | ZONE_LO | ZONE_HI => 2,
        i if i >= CTL => 3,
        _ => 1,
    }
}

fn arp_header_max() -> u32 {
    midifx::arp::RANGE
}

/// The Arpeggiator's Control and Note Order area, then the grid.
fn arp_editor(ui: &mut egui::Ui, v: &mut [f32], st: &Status, playing: bool, changed: &mut Option<(&'static str, bool)>, cmd: &mut Option<&'static str>) {
    use midifx::arp::*;
    ui.horizontal(|ui| {
        // playing: Play turns arpeggiation on / off; stopped: it runs the arpeggio from its
        // first step (or stops it) without the song
        let play = v[PLAY as usize] >= 0.5;
        let lit = if playing { play } else { play && st.free };
        if ui.add(egui::Button::selectable(lit, "Play")).on_hover_text("Starts or stops arpeggiation (while Logic is stopped: from the first step)").clicked() {
            if playing || !play {
                v[PLAY as usize] = if play { 0.0 } else { 1.0 };
                *changed = Some(("Arpeggiator Play", true));
            }
            if !playing {
                *cmd = Some(if lit { "Stop" } else { "Play" });
            }
        }
        let latch = v[LATCH as usize] >= 0.5;
        if ui.add(egui::Button::selectable(latch, "Latch")).clicked() {
            v[LATCH as usize] = if latch { 0.0 } else { 1.0 };
            *changed = Some(("Arpeggiator Latch", true));
        }
        if ui.button("Clear").on_hover_text("Empties the latch memory and stops the arpeggio").clicked() {
            *cmd = Some("Clear");
        }
        if ui.button("Delete Last").clicked() {
            *cmd = Some("Delete Last");
        }
        // Silent Capture (extended parameters): notes are captured step by step without the
        // arpeggiator playing; on stops it and engages Latch Add, off brings Play back and
        // Latch to Transpose
        let mut silent = v[SILENT] >= 0.5;
        if ui.checkbox(&mut silent, "Silent Capture").on_hover_text("Captures notes step by step without hearing the arpeggiator (Latch Add)").changed() {
            set_silent(v, silent);
            *changed = Some(("Arpeggiator Silent Capture", true));
        }
        let rate = midifx::params("Arpeggiator").into_iter().find(|p| p.id == RATE).map(|p| p.choices).unwrap_or(&[]);
        let r = v[RATE as usize].round() as usize;
        egui::ComboBox::from_id_salt("arp-rate").selected_text(format!("Rate {}", rate.get(r).copied().unwrap_or(""))).show_ui(ui, |ui| {
            // (longest first, as Logic's menu)
            for i in midifx::arp::RATE_MENU.iter().map(|m| m.1) {
                let Some(n) = rate.get(i) else { continue };
                if ui.selectable_label(i == r, *n).clicked() {
                    v[RATE as usize] = i as f32;
                    *changed = Some(("Arpeggiator Rate", true));
                }
            }
        });
        // the Rate LED: blinks at the rate (each step) and briefly changes colour at each new cycle
        let (lr, _) = ui.allocate_exact_size(vec2(12.0, 12.0), Sense::hover());
        let led_key = ui.id().with("arp-led");
        let now = ui.input(|i| i.time);
        let (mut last_step, mut last_cycle, mut step_t, mut cycle_t) = ui.data(|d| d.get_temp::<(Option<usize>, u32, f64, f64)>(led_key)).unwrap_or((None, 0, -1.0, -1.0));
        if st.step != last_step {
            last_step = st.step;
            step_t = now;
        }
        if st.cycle != last_cycle {
            last_cycle = st.cycle;
            cycle_t = now;
        }
        ui.data_mut(|d| d.insert_temp(led_key, (last_step, last_cycle, step_t, cycle_t)));
        let col = if st.step.is_some() && now - cycle_t < 0.12 { Color32::from_rgb(0xf2, 0x9a, 0x2c) } else if st.step.is_some() && now - step_t < 0.08 { look::accent() } else { look::group_bg() };
        ui.painter().circle_filled(lr.center(), 5.0, col);
        if st.step.is_some() {
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(30));
        }
    });
    ui.horizontal(|ui| {
        for (i, n) in ["Up", "Down", "Up/Down", "Outside-in", "Random", "As Played"].iter().enumerate() {
            if ui.add(egui::Button::selectable(v[ORDER as usize].round() as usize == i, *n)).clicked() {
                v[ORDER as usize] = i as f32;
                *changed = Some(("Arpeggiator Note Order", true));
            }
        }
        // As Played: an open lock; clicking it locks the current note order for new arpeggios
        // (a closed lock), clicking the closed lock clears it; saved with the setting
        if v[ORDER as usize].round() as usize == 5 && v.len() > LOCK + LOCK_N {
            let locked = v[LOCK] >= 0.5;
            let (lr, resp) = ui.allocate_exact_size(vec2(18.0, 18.0), Sense::click());
            let icon = if locked { crate::glyphs::ph::LOCK } else { crate::glyphs::ph::LOCK_OPEN };
            crate::glyphs::paint(ui.painter(), lr, icon, 14.0, if locked { look::accent() } else { look::text() });
            let resp = resp.on_hover_text(if locked { "Clears the locked note order" } else { "Locks the current note order for new arpeggios" });
            if resp.clicked() {
                if locked {
                    v[LOCK] = 0.0;
                    for k in 0..LOCK_N {
                        v[LOCK + 1 + k] = 0.0;
                    }
                    *changed = Some(("Arpeggiator Unlock Note Order", true));
                } else {
                    let ranks = lock_ranks(&st.order);
                    v[LOCK] = 1.0;
                    for k in 0..LOCK_N {
                        v[LOCK + 1 + k] = ranks.get(k).map_or(0.0, |r| (*r + 1) as f32);
                    }
                    *changed = Some(("Arpeggiator Lock Note Order", true));
                }
            }
        }
    });
    ui.horizontal(|ui| {
        ui.label("Variation");
        for i in 0..4 {
            if ui.add(egui::Button::selectable(v[VARIATION as usize].round() as usize == i, format!("{}", i + 1))).clicked() {
                v[VARIATION as usize] = i as f32;
                *changed = Some(("Arpeggiator Variation", true));
            }
        }
        ui.separator();
        let inv = v[OCT_MODE as usize] >= 0.5;
        if ui.add(egui::Button::selectable(inv, if inv { "Inversions" } else { "Oct Range" })).on_hover_text("Switches the four positions between Octave Range and Inversions").clicked() {
            v[OCT_MODE as usize] = if inv { 0.0 } else { 1.0 };
            *changed = Some(("Arpeggiator Oct Range/Inversions", true));
        }
        for i in 0..4 {
            if ui.add(egui::Button::selectable(v[RANGE as usize].round() as usize == i, format!("{}", i + 1))).clicked() {
                v[RANGE as usize] = i as f32;
                *changed = Some(("Arpeggiator Range", true));
            }
        }
    });
    ui.add_space(4.0);
    // the grid (Grid mode); in Live mode it shows but doesn't edit
    let grid = v[PATTERN as usize] >= 0.5;
    ui.horizontal(|ui| {
        if ui.add(egui::Button::selectable(!grid, "Live")).clicked() {
            v[PATTERN as usize] = 0.0;
            *changed = Some(("Arpeggiator Live", true));
        }
        if ui.add(egui::Button::selectable(grid, "Grid")).clicked() {
            v[PATTERN as usize] = 1.0;
            *changed = Some(("Arpeggiator Grid", true));
        }
        ui.label(format!("Steps: {}", v[GRID_LEN as usize].round()));
    });
    // Live mode: Rest / Tie / Chord at the current step (Latch only), and the arrow that
    // captures the live steps into the grid and switches to Grid
    if !grid {
        ui.horizontal(|ui| {
            let step = st.step.unwrap_or(0);
            for (kind, label, tip) in [
                (LIVE_REST, "Rest", "Inserts a rest at the current step (needs a key held, except in Latch Add)"),
                (LIVE_TIE, "Tie", "Inserts a tie at the current step"),
                (LIVE_CHORD, "Chord", "Inserts a chord step: all held or latched notes at their own velocities"),
            ] {
                let lit = v[LIVE + step.min(STEPS - 1)].round() as u8 == kind;
                if ui.add(egui::Button::selectable(lit, label)).on_hover_text(format!("{tip}. Works only with Latch on")).clicked() && live_set(v, step, kind, !st.input.is_empty()) {
                    *changed = Some(("Arpeggiator Live Step", true));
                }
            }
            if ui.button("Capture \u{2192} Grid").on_hover_text("Captures the current velocities, rests, ties and chords into the grid (replacing it) and switches to Grid").clicked() {
                capture_live(v, &st.live_vel);
                *changed = Some(("Arpeggiator Capture To Grid", true));
            }
        });
    }
    // Grid mode: the Pattern pop-up (supplied and user patterns, Save Pattern as…, Delete User
    // Pattern, Previous / Next; arppat.rs)
    if grid {
        if let Some(w) = crate::arppat::bar(ui, v) {
            *changed = Some((w, true));
        }
    }
    let len = (v[GRID_LEN as usize].round() as usize).clamp(1, STEPS);
    let (gr, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 110.0), Sense::click_and_drag());
    let p = ui.painter_at(gr);
    p.rect_filled(gr, 4.0, look::lcd_bg());
    // 16 steps show at a time; the scroll bar below moves to the others
    let shown = 16usize;
    let off_id = egui::Id::new("arp-grid-offset");
    let off = ui.ctx().data(|d| d.get_temp::<usize>(off_id)).unwrap_or(0).min(STEPS - shown);
    let w = gr.width() / shown as f32;
    let bars_top = gr.min.y + 18.0;
    let bars_bottom = gr.max.y - 30.0;
    for i in 0..shown {
        let s = off + i;
        let b = DATA + s * STEP_FLOATS;
        let x0 = gr.min.x + i as f32 * w;
        // (Live mode shows the live steps' velocities, rests, ties and chords; no editing)
        let live_kind = v[LIVE + s].round() as u8;
        let (on, vel, step_len, tie, chord) = if grid {
            (v[b] >= 0.5, v[b + 1], v[b + 2], v[b + 3] >= 0.5, v[b + 4] >= 0.5)
        } else {
            (live_kind != LIVE_REST, st.live_vel.get(s).copied().unwrap_or(0) as f32, 100.0, live_kind == LIVE_TIE, live_kind == LIVE_CHORD)
        };
        let active = s < len;
        // the cycle length bar with its running light
        let cb = Rect::from_min_size(pos2(x0 + 1.0, gr.min.y + 3.0), vec2(w - 2.0, 8.0));
        p.rect_filled(cb, 2.0, if st.step == Some(s) { look::accent() } else if active { look::text_dim().gamma_multiply(0.5) } else { look::group_bg() });
        let h = (bars_bottom - bars_top) * vel.clamp(0.0, 127.0) / 127.0;
        let bw = (w - 3.0) * (step_len.clamp(1.0, 100.0) / 100.0);
        let col = if !active { look::group_bg() } else if !on { look::text_dim().gamma_multiply(0.3) } else if tie { Color32::from_rgb(0xd6, 0x9a, 0x3a) } else { look::lcd_text() };
        p.rect_filled(Rect::from_min_max(pos2(x0 + 1.5, bars_bottom - h), pos2(x0 + 1.5 + bw, bars_bottom)), 1.0, col);
        // on/off, tie, chord buttons
        let row = |k: usize| Rect::from_min_size(pos2(x0 + 1.0, bars_bottom + 2.0 + k as f32 * 9.0), vec2(w - 2.0, 8.0));
        p.rect_filled(row(0), 1.5, if on { look::accent().gamma_multiply(0.8) } else { look::group_bg() });
        p.rect_filled(row(1), 1.5, if tie { Color32::from_rgb(0xd6, 0x9a, 0x3a) } else { look::group_bg() });
        p.rect_filled(row(2), 1.5, if chord { Color32::from_rgb(0x8e, 0x6c, 0xd6) } else { look::group_bg() });
    }
    p.text(pos2(gr.max.x - 4.0, gr.max.y - 3.0), Align2::RIGHT_BOTTOM, "on / tie / chord", look::regular(9.0), look::lcd_dim());
    if grid {
        if let Some(pp) = resp.interact_pointer_pos() {
            let s = off + (((pp.x - gr.min.x) / w).floor().max(0.0) as usize).min(shown - 1);
            let b = DATA + s * STEP_FLOATS;
            let origin = ui.input(|i| i.pointer.press_origin()).map_or(s, |o| off + (((o.x - gr.min.x) / w).floor().max(0.0) as usize).min(shown - 1));
            if pp.y < bars_top - 4.0 && resp.dragged() {
                // the cycle length bar's end: drag to change the grid length
                v[GRID_LEN as usize] = (s + 1) as f32;
                *changed = Some(("Arpeggiator Grid Length", false));
            } else if pp.y < bars_top - 4.0 && resp.clicked() {
                v[GRID_LEN as usize] = (s + 1) as f32;
                *changed = Some(("Arpeggiator Grid Length", true));
            } else if pp.y < bars_bottom {
                if resp.dragged() || resp.clicked() {
                    let shift = ui.input(|i| i.modifiers.shift);
                    let horiz = ui.input(|i| i.pointer.delta().x.abs() > i.pointer.delta().y.abs());
                    if resp.dragged() && horiz && s > origin {
                        // a bar dragged into the next step ties to it (a rest step turns on; Chord follows)
                        crate::arpzones::tie_into(v, s - 1, s);
                    } else if resp.dragged() && horiz {
                        // left / right: the step's length, 25 / 50 / 75 / 100 % (Shift: free)
                        let frac = ((pp.x - (gr.min.x + (s - off) as f32 * w)) / w).clamp(0.05, 1.0) * 100.0;
                        v[b + 2] = if shift { frac.round() } else { ((frac / 25.0).round() * 25.0).clamp(25.0, 100.0) };
                    } else {
                        v[b + 1] = ((bars_bottom - pp.y) / (bars_bottom - bars_top) * 127.0).round().clamp(1.0, 127.0);
                    }
                    *changed = Some(("Arpeggiator Step", resp.clicked()));
                }
            } else if resp.clicked() {
                let k = (((pp.y - bars_bottom - 2.0) / 9.0).floor().max(0.0) as usize).min(2);
                let i = b + [0, 3, 4][k];
                v[i] = if v[i] >= 0.5 { 0.0 } else { 1.0 };
                *changed = Some(("Arpeggiator Step", true));
            }
        }
    }
    // the scroll bar to the grid steps not shown
    let mut off_v = off as f32;
    ui.horizontal(|ui| {
        ui.spacing_mut().slider_width = (ui.available_width() - 120.0).max(60.0);
        ui.add(egui::Slider::new(&mut off_v, 0.0..=(STEPS - shown) as f32).step_by(1.0).show_value(false).text(format!("Steps {}\u{2013}{}", off + 1, off + shown)));
    });
    ui.ctx().data_mut(|d| d.insert_temp(off_id, off_v.round() as usize));
    // Controller Learn: pick a pair, move a hardware controller; it is assigned to that pair's
    // Destination. Gives up after 20 seconds without input.
    let lk = egui::Id::new("arp-ctl-learn");
    let now = ui.input(|i| i.time);
    let mut learning: Option<(usize, f64)> = ui.data(|d| d.get_temp::<Option<(usize, f64)>>(lk)).flatten();
    if let Some((k, t0)) = learning {
        if let Some((_, code)) = st.learned.filter(|l| l.0 == k).filter(|_| now - t0 > 0.2) {
            v[CTL as usize + 2 * k] = code as f32;
            *changed = Some(("Arpeggiator Learn Controller", true));
            learning = None;
        } else if learn_expired(t0, now) {
            *cmd = Some("Stop Learn");
            learning = None;
        } else {
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(500));
        }
    }
    ui.horizontal(|ui| {
        ui.label("Controller Learn");
        for k in 0..4usize {
            let this = learning.map(|l| l.0) == Some(k);
            let label = if this { "Move a controller\u{2026}".to_string() } else { format!("Learn {}", k + 1) };
            if ui.add(egui::Button::selectable(this, label)).on_hover_text("Move a hardware controller to assign it to this pair's Destination (ends after 20 s)").clicked() {
                if this {
                    *cmd = Some("Stop Learn");
                    learning = None;
                } else {
                    *cmd = Some(["Learn Controller 1", "Learn Controller 2", "Learn Controller 3", "Learn Controller 4"][k]);
                    learning = Some((k, now));
                }
            }
        }
    });
    ui.data_mut(|d| d.insert_temp(lk, learning));
    // the output notes on a keyboard
    let kbd_group = ui.ctx().data(|d| d.get_temp::<u8>(egui::Id::new("arp-adv-group"))).unwrap_or(0) == 2;
    // remote keys played: the window's copy follows what the Remote zone changed
    let rk = ui.id().with("arp-remote-seq");
    let seen = ui.data(|d| d.get_temp::<u32>(rk)).unwrap_or(st.remote_seq);
    if st.remote_seq != seen {
        for (i, x) in &st.remote {
            if let Some(slot) = v.get_mut(*i) {
                *slot = *x;
            }
        }
        if !st.remote.is_empty() {
            *changed = Some(("", false));
        }
    }
    ui.data_mut(|d| d.insert_temp(rk, st.remote_seq));
    crate::arpzones::keyboard_section(ui, v, st, kbd_group, changed);
}

fn chord_editor(app: &mut App, ui: &mut egui::Ui, t: usize, v: &mut Vec<f32>, st: &Status, changed: &mut Option<(&'static str, bool)>) {
    use midifx::chord::*;
    let multi = v[MODE as usize] >= 0.5;
    let learn = app.mfx.learn;
    // Learn Remote (a key on the MIDI keyboard toggles Learn): the chord the keyboard left
    // is stored into the setting
    let sk = ui.id().with(("ct-seq", t));
    let seen = ui.data(|d| d.get_temp::<u32>(sk)).unwrap_or(st.learn_seq);
    if st.learn_seq != seen {
        if let Some((slot, key, notes)) = &st.chord_edit {
            set_chord(v, *slot, *key, notes);
            *changed = Some(("Learn Chord", true));
        }
    }
    ui.data_mut(|d| d.insert_temp(sk, st.learn_seq));
    if st.learn_state != 0 {
        ui.label(egui::RichText::new(if st.learn_state == 1 { "Learn Remote: play the trigger key" } else { "Learn Remote: play the chord's notes" }).small());
        ui.ctx().request_repaint_after(std::time::Duration::from_millis(100));
    }
    ui.horizontal(|ui| {
        if ui.add(egui::Button::selectable(!multi, "Single")).clicked() {
            v[MODE as usize] = 0.0;
            *changed = Some(("Chord Trigger Mode", true));
        }
        if ui.add(egui::Button::selectable(multi, "Multi")).clicked() {
            v[MODE as usize] = 1.0;
            *changed = Some(("Chord Trigger Mode", true));
        }
        ui.separator();
        let label = match learn {
            None => "Learn",
            Some(None) => "Trigger Key",
            Some(Some(_)) => "Chord",
        };
        if ui.add(egui::Button::selectable(learn.is_some(), label)).on_hover_text("Learn: click a trigger key, then the chord's notes below; Learn again ends").clicked() {
            app.mfx.learn = if learn.is_some() { None } else { Some(None) };
        }
        let clear_label = if app.mfx.clear_armed { "Trigger Key" } else { "Clear" };
        if ui.button(clear_label).on_hover_text("Single: erases the chord. Multi: click a trigger key to erase its chord (Alt-click: all)").clicked() {
            if !multi {
                set_chord(v, 128, -1, &[]);
                *changed = Some(("Clear Chord", true));
            } else if ui.input(|i| i.modifiers.alt) {
                for k in 0..128 {
                    set_chord(v, k, -1, &[]);
                }
                *changed = Some(("Clear All Chords", true));
            } else {
                app.mfx.clear_armed = !app.mfx.clear_armed;
            }
        }
    });
    let (lo, hi) = (v[LO as usize].round() as u8, v[HI as usize].round() as u8);
    // the upper keyboard: the trigger range (blue), incoming notes, dots on keys with chords
    let dots: Vec<u8> = (0..128u8).filter(|&k| if multi { !chord_of(v, k as usize).1.is_empty() } else { chord_of(v, 128).0 == k as i32 }).collect();
    // the range bar above it: the handles set the Trigger range; in Multi mode its middle moves
    // the range and transposes all memorized chords
    let (bar, _) = ui.allocate_exact_size(vec2(ui.available_width(), 12.0), Sense::hover());
    let (ur, _) = ui.allocate_exact_size(vec2(ui.available_width(), 50.0), Sense::hover());
    let drag = crate::arpzones::interval_bar(ui, egui::Id::new("ct-range"), Rect::from_min_max(pos2(ur.min.x, bar.min.y), pos2(ur.max.x, bar.max.y)), ur, 24, 96, lo.min(hi) as i32, lo.max(hi) as i32, multi, Color32::from_rgb(0x2a, 0x6c, 0xd6), "Range");
    if crate::arpzones::apply_range_drag(v, drag, multi) {
        *changed = Some(("Chord Trigger Range", false));
    }
    let (lo, hi) = (v[LO as usize].round() as u8, v[HI as usize].round() as u8);
    if let Some(key) = keyboard(ui, ur, 24, 96, &st.input, &dots, Some((lo, hi)), "ct-upper") {
        if app.mfx.clear_armed {
            set_chord(v, key as usize, -1, &[]);
            app.mfx.clear_armed = false;
            *changed = Some(("Clear Chord", true));
        } else if learn.is_some() {
            app.mfx.learn = Some(Some(key));
            if !multi {
                // Single: one chord, learned relative to its trigger key
                let notes = chord_of(v, 128).1;
                set_chord(v, 128, key as i32, &notes);
                *changed = Some(("Learn Chord", true));
            }
        } else {
            let notes = midifx::chord::ChordTrigger::notes_for(v, key);
            let mut e = app.engine.lock().unwrap_or_else(|e| e.into_inner());
            for n in notes {
                e.live_note(t, n, 100);
                e.live_note(t, n, 0);
            }
        }
    }
    ui.label(egui::RichText::new(format!("Trigger range {} – {}", midifx::note_name(lo.min(hi)), midifx::note_name(lo.max(hi)))).small());
    // the lower keyboard: the chord's notes (click during Learn to add / remove them)
    let cur = match learn {
        Some(Some(k)) => if multi { chord_of(v, k as usize).1 } else { chord_of(v, 128).1 },
        _ => st.output.clone(),
    };
    let (lr, _) = ui.allocate_exact_size(vec2(ui.available_width(), 50.0), Sense::hover());
    // (notes played outside the trigger range pass through: lit on the lower keyboard)
    let outside: Vec<u8> = st.input.iter().copied().filter(|&n| n < lo.min(hi) || n > lo.max(hi)).collect();
    if let Some(note) = keyboard(ui, lr, 24, 96, &outside, &cur, None, "ct-lower") {
        if let Some(Some(k)) = learn {
            let slot = if multi { k as usize } else { 128 };
            let (key, mut notes) = chord_of(v, slot);
            if let Some(i) = notes.iter().position(|&n| n == note) {
                notes.remove(i);
            } else if notes.len() < NOTES {
                notes.push(note);
                let mut e = app.engine.lock().unwrap_or_else(|e| e.into_inner());
                e.live_note(t, note, 100);
                e.live_note(t, note, 0);
            }
            notes.sort();
            set_chord(v, slot, if multi { k as i32 } else if key >= 0 { key } else { k as i32 }, &notes);
            *changed = Some(("Learn Chord", true));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clip_length_resets_at_region_end() {
        let mut t = lg_core::Track::new("K", lg_core::TrackKind::Instrument);
        let mut r = lg_core::Region { name: "r".into(), start: 0, length: 3840, notes: Vec::new(), audio: None, muted: false, source: None, origin: None, props: Default::default(), ext: Default::default() };
        r.ext.events.push(lg_core::events::Control { kind: 0xB0, channel: 0, pos: 10, number: 1, value: 90 });
        t.regions.push(r);
        let c = region_controls_with(&t, 100_000, [true; 6]);
        assert_eq!(c.last(), Some(&(3840, Msg::Cc { ch: 0, num: 1, val: 0 })));
        // only kinds the region holds; none when unticked
        assert_eq!(c.len(), 2);
        assert_eq!(region_controls_with(&t, 100_000, [false; 6]).len(), 1);
    }

    #[test]
    fn region_controls_follow_region_and_loop() {
        let mut t = lg_core::Track::new("K", lg_core::TrackKind::Instrument);
        let mut r = lg_core::Region { name: "r".into(), start: 3840, length: 3840, notes: Vec::new(), audio: None, muted: false, source: None, origin: None, props: Default::default(), ext: Default::default() };
        r.ext.events.push(lg_core::events::Control { kind: 0xB0, channel: 0, pos: 100, number: 1, value: 64 });
        r.ext.events.push(lg_core::regions::bend_event(200, 0, 0));
        r.ext.events.push(lg_core::events::Control { kind: 0xB0, channel: 0, pos: 5000, number: 1, value: 1 });
        r.props.looped = true;
        r.props.loop_to = 3840 * 3;
        t.regions.push(r);
        let c = region_controls(&t, 100_000);
        // two in the region (the one past its end is not played), repeated once by the loop
        assert_eq!(c.iter().map(|x| x.0).collect::<Vec<_>>(), vec![3940, 4040, 7780, 7880]);
        assert_eq!(c[1].1, Msg::Bend { ch: 0, val: 0 });
    }
}
