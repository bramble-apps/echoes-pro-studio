//! Logic's Touch Bar screens, as an on-screen strip (View ▸ Show Touch Bar): Linux PCs have no
//! Touch Bar, so Studio draws one the size of the Mac's (1085 × 30 pt) floating at the bottom of
//! the window, with the main area left of a Control Strip.
//!
//! Screens (Logic Pro's guide, "Touch Bar shortcuts"):
//! - Toolbar (shown first): Smart Controls, Go to Selection Start, Play from Selection, Go to
//!   Project Start, Play or Stop, Record, Cycle, Move Locators Backward / Forward by Cycle Length.
//! - Smart Controls: the Smart Controls button (to Configuration), Level (hold: a slider until
//!   released; tap: a Level slider screen with Close), then the Smart Controls pane's controls of
//!   the selected track: knobs with a colour line under the name (hold: slider; tap: its own
//!   slider screen), buttons toggle.
//! - Configuration: Close, Smart Controls, Overview, Key Commands and Audio (audio tracks),
//!   Keyboard (instrument tracks) or Drum Pads (Drummer and drum patches).
//! - Overview: the Tracks area with regions as thin lines in their track type colour, the view
//!   rectangle and the playhead line; dragging the rectangle scrolls, dragging the line moves
//!   the playhead; the Overview button returns to Configuration.
//! - Key Commands: the Toolbar's transport plus Key Commands; holding Command, Option, Control or
//!   Shift shows Logic's modifier screens (edits, tools, automation and tracks, windows), some
//!   following the focused window (Mixer: strip types; Score: instrument names and page rulers).
//! - Audio: Input (mono / stereo and the input), Gain, Record Enable, Input Monitoring, Level.
//! - Keyboard: octave buttons, Scale (root and mode) and keys playing the selected instrument.
//! - Drum Pads: Close, Banks (three banks of pads), Repeat (with a note division slider: the held
//!   pad repeats), Velocity and the pads.

#[allow(unused_imports)]
use crate::menuscroll::{PopupFit as _, ResponseFit as _, UiFit as _};
use egui::{pos2, vec2, Align2, Color32, Rect, Sense, Stroke};

use crate::app::App;
use crate::glyphs::{ph, ph_fill};
use crate::look;

pub const COMMANDS: &[&str] = &["Show Touch Bar"];

pub const W: f32 = 1085.0;
pub const H: f32 = 30.0;
const STRIP_W: f32 = 120.0;
const GAP: f32 = 6.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Screen {
    #[default]
    Toolbar,
    SmartControls,
    Config,
    Overview,
    KeyCommands,
    Audio,
    Keyboard,
    DrumPads,
    /// A slider screen with Close: the track's Level, or Smart Control n.
    Slider(Option<usize>),
}

/// The modifier screens of Key Commands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mods {
    None,
    Command,
    Option,
    Control,
    Shift,
}

#[derive(Clone, Debug)]
pub struct State {
    pub shown: bool,
    pub screen: Screen,
    /// Keyboard: the lowest C; Scale: (root, mode index) when on.
    pub octave: i8,
    pub scale: Option<(u8, usize)>,
    /// Drum Pads: the bank (0–2), Repeat on and its division (ticks), the velocity.
    pub bank: usize,
    pub repeat: bool,
    pub repeat_div: u32,
    pub velocity: u8,
    /// A held button turned slider: (control, value at the press, press time, x at the press).
    held: Option<(Option<usize>, f32, f64, f32)>,
    /// Keys / pads sounding: (track, pitch), and the next repeat (seconds).
    sounding: Vec<(usize, u8)>,
    next_repeat: f64,
}

impl Default for State {
    fn default() -> Self {
        State { shown: false, screen: Screen::Toolbar, octave: 3, scale: None, bank: 0, repeat: false, repeat_div: 240, velocity: 100, held: None, sounding: Vec::new(), next_repeat: 0.0 }
    }
}

fn state_id() -> egui::Id {
    egui::Id::new("lg-touchbar")
}

fn with<R>(ctx: &egui::Context, f: impl FnOnce(&mut State) -> R) -> R {
    ctx.data_mut(|d| f(d.get_temp_mut_or_default::<State>(state_id())))
}

pub fn is_shown(ctx: &egui::Context) -> bool {
    with(ctx, |s| s.shown)
}

/// View ▸ Show / Hide Touch Bar.
pub fn command(ctx: &egui::Context, name: &str) -> bool {
    match name {
        "Show Touch Bar" | "Hide Touch Bar" | "Show/Hide Touch Bar" => with(ctx, |s| s.shown = !s.shown),
        _ => return false,
    }
    true
}

pub fn menu_label(ctx: &egui::Context, label: &str) -> Option<String> {
    (label == "Show Touch Bar" && is_shown(ctx)).then(|| "Hide Touch Bar".into())
}

/// The Toolbar screen's transport buttons: (label, command).
pub const TRANSPORT: [(&str, &str); 8] = [
    (ph::ARROW_LINE_LEFT, "Go to Selection Start"),
    (ph_fill::FAST_FORWARD, "Play from Selection"),
    (ph_fill::SKIP_BACK, "Go to Beginning"),
    (ph_fill::PLAY, "Play or Stop"),
    (ph_fill::RECORD, "Record"),
    (ph::REPEAT, "Toggle Cycle Mode"),
    (ph::CARET_LINE_LEFT, "Move Locators Backwards by Cycle Length / Loop Backwards by Loop Length"),
    (ph::CARET_LINE_RIGHT, "Move Locators Forward by Cycle Length / Loop Forward by Loop Length"),
];

/// The Key Commands screen while a modifier is held: (label, command).
pub fn modifier_buttons(m: Mods, midi_editor: bool, mixer: bool, score: bool) -> Vec<(&'static str, &'static str)> {
    match m {
        Mods::Command => vec![
            ("Split", "Split Regions/Events at Playhead Position"),
            ("Split by Locators", "Split Regions/Events at Locators or Marquee Selection"),
            if midi_editor { ("Legato", "Note Force Legato (Selected/Any)") } else { ("Crop", "Crop Regions/Cells Outside Locators/Playable Range or Marquee Selection") },
            ("Join", "Join Regions/Notes"),
            ("Repeat", "Repeat Regions/Cells/Events"),
            if midi_editor { ("Quantize", "Quantize Selected Regions/Cells/Events") } else { ("Repeat Section", "Repeat Section Between Locators (Global)") },
            ("Shuffle ◂", "Shuffle Left"),
            ("Shuffle ▸", "Shuffle Right"),
        ],
        Mods::Option => vec![
            ("Pointer", "Set Pointer Tool"),
            ("Marquee", "Set Marquee Tool"),
            ("Scissors", "Set Scissors Tool"),
            ("Join", "Set Join Tool"),
            ("Pencil", "Set Pencil Tool"),
            ("Fade", "Set Fade Tool"),
            ("Brush", "Set Brush Tool"),
            ("Finger", "Finger Tool"),
        ],
        Mods::Control => vec![
            ("Automation", "Show/Hide Automation"),
            ("Touch/Read", "Toggle Selected Tracks or Channel Strips Automation Touch/Read"),
            ("Read/Off", "tb: Read/Off"),
            ("Flex", "Show/Hide Flex Pitch/Time"),
            ("Groups", "Enable/Disable Groups"),
            ("+ Audio", "New Audio Track"),
            ("+ Instrument", "New Software Instrument Track"),
            ("+ Drummer", "tb: New Drummer Track"),
        ],
        Mods::Shift if mixer => vec![
            ("Audio", "Show/Hide Audio Channel Strips"),
            ("Instrument", "Show/Hide Instrument Channel Strips"),
            ("Aux", "Show/Hide Auxiliary Channel Strips"),
            ("Output", "Show/Hide Output Channel Strips"),
        ],
        Mods::Shift if score => vec![("Instrument Names", "Show/Hide Instrument Names"), ("Page Rulers", "Show/Hide Page Rulers")],
        Mods::Shift => vec![
            ("Colors", "Show Colors"),
            ("Tuner", "Show/Hide Tuner"),
            ("Processing", "Selection-Based Processing…"),
            ("Plug-ins", "tb: Plug-ins"),
            ("Event Float", "Show/Hide Event Float"),
            ("Groups", "Open Group Settings…"),
            ("Note Repeat", "Note Repeat"),
            ("Spot Erase", "Spot Erase"),
        ],
        Mods::None => Vec::new(),
    }
}

/// Runs a button's command: a key command, or one of the Touch Bar's own ("tb: …").
pub fn run(app: &mut App, ctx: &egui::Context, cmd: &str) -> bool {
    match cmd {
        // Read/Off: the selected track's automation mode between Read and Off
        "tb: Read/Off" => {
            let Some(t) = app.selected_track else { return true };
            let m = app.auto_mode.get(&t).copied().unwrap_or_default();
            app.auto_mode.insert(t, if m == crate::automation::AutoMode::Off { crate::automation::AutoMode::Read } else { crate::automation::AutoMode::Off });
            app.dirty = true;
            true
        }
        "tb: New Drummer Track" => {
            add_drummer_below(app);
            true
        }
        // the selected track's first plug-in window: its instrument, else its first insert
        "tb: Plug-ins" => {
            let Some(t) = app.selected_track else { return true };
            let audio = app.project.as_ref().and_then(|p| p.tracks.get(t)).is_some_and(|tr| tr.kind == lg_core::TrackKind::Audio);
            if audio {
                app.mix.fx_window = if app.mix.fx_window == Some((t, 0)) { None } else { Some((t, 0)) };
            } else {
                app.plugin_window = if app.plugin_window == Some(t) { None } else { Some(t) };
            }
            true
        }
        c => app.key_command(ctx, c),
    }
}

/// The fifth Configuration button by the selected track: Audio, Keyboard or Drum Pads.
pub fn fifth(app: &App) -> (&'static str, Screen) {
    let Some(t) = app.selected_track else { return ("Keyboard", Screen::Keyboard) };
    let kind = app.project.as_ref().and_then(|p| p.tracks.get(t)).map(|tr| tr.kind);
    match kind {
        Some(lg_core::TrackKind::Audio) => ("Audio", Screen::Audio),
        _ if crate::stepseq::is_drums(app, t) => ("Drum Pads", Screen::DrumPads),
        _ => ("Keyboard", Screen::Keyboard),
    }
}

/// The Keyboard screen's notes: from the octave's C, all keys, or with Scale only the scale's.
pub fn keyboard_notes(octave: i8, scale: Option<(u8, usize)>, n: usize) -> Vec<u8> {
    let lo = ((octave as i32 + 2) * 12).clamp(0, 115);
    (lo..128).filter(|&p| scale.is_none_or(|(root, mode)| crate::stepinsp::in_scale(p as u8, root, mode))).take(n).map(|p| p as u8).collect()
}

/// The Drum Pads of a bank: 16 General MIDI drum notes per bank from Kick (36).
pub fn bank_pads(bank: usize) -> Vec<u8> {
    let lo = 36 + 16 * bank.min(2) as u8;
    (lo..lo + 16).collect()
}

fn button(ui: &mut egui::Ui, r: Rect, id: egui::Id, text: &str, on: bool, line: Option<Color32>) -> egui::Response {
    let resp = ui.interact(r, id, Sense::click_and_drag());
    let fill = if on { Color32::from_gray(0x8a) } else if resp.is_pointer_button_down_on() { Color32::from_gray(0x5c) } else { Color32::from_gray(0x3c) };
    let p = ui.painter();
    p.rect_filled(r, 6.0, fill);
    // icon-font glyphs (the transport) drawn as icons, Record in red
    if text.chars().next().is_some_and(|c| c >= '\u{F0000}') {
        let col = if text == ph_fill::RECORD { look::record_red() } else { Color32::WHITE };
        crate::glyphs::paint(p, r, text, 16.0, col);
    } else {
        p.text(r.center() - vec2(0.0, if line.is_some() { 1.5 } else { 0.0 }), Align2::CENTER_CENTER, text, look::regular(12.5), Color32::WHITE);
    }
    if let Some(c) = line {
        p.hline(r.x_range().shrink(r.width() * 0.2), r.max.y - 4.0, Stroke::new(2.0, c));
    }
    resp
}

/// Lays `n` equal buttons over `area`.
fn slots(area: Rect, n: usize) -> Vec<Rect> {
    if n == 0 {
        return Vec::new();
    }
    let w = (area.width() - GAP * (n as f32 - 1.0)) / n as f32;
    (0..n).map(|i| Rect::from_min_size(pos2(area.min.x + i as f32 * (w + GAP), area.min.y), vec2(w, area.height()))).collect()
}

fn track_level(app: &App) -> f32 {
    app.selected_track.and_then(|t| app.project.as_ref()?.tracks.get(t)).map_or(0.0, |tr| crate::automation::db_to_logic(tr.volume_db) / 127.0)
}

fn set_track_level(app: &mut App, v: f32) {
    let Some(t) = app.selected_track else { return };
    if let Some(tr) = app.project.as_mut().and_then(|p| p.tracks.get_mut(t)) {
        tr.volume_db = crate::automation::logic_to_db(v.clamp(0.0, 1.0) * 127.0);
    }
    app.sync_mix();
    app.dirty = true;
}

/// A slider across `r` (value 0..1), dragged anywhere on it.
fn slider(ui: &mut egui::Ui, r: Rect, id: egui::Id, label: &str, v: f32) -> Option<f32> {
    let resp = ui.interact(r, id, Sense::click_and_drag());
    let p = ui.painter();
    p.rect_filled(r, 6.0, Color32::from_gray(0x2a));
    let track = Rect::from_min_max(pos2(r.min.x + 90.0, r.center().y - 2.0), pos2(r.max.x - 12.0, r.center().y + 2.0));
    p.text(pos2(r.min.x + 10.0, r.center().y), Align2::LEFT_CENTER, label, look::regular(12.5), Color32::WHITE);
    p.rect_filled(track, 2.0, Color32::from_gray(0x55));
    let x = track.min.x + track.width() * v.clamp(0.0, 1.0);
    p.rect_filled(Rect::from_min_max(track.min, pos2(x, track.max.y)), 2.0, look::accent());
    p.circle_filled(pos2(x, track.center().y), 9.0, Color32::from_gray(0xe8));
    if resp.dragged() || resp.clicked() {
        let px = resp.interact_pointer_pos()?.x;
        return Some(((px - track.min.x) / track.width()).clamp(0.0, 1.0));
    }
    let mut sv = v;
    if crate::finescroll::apply(ui, &resp, &mut sv, 0.0, 1.0) {
        return Some(sv);
    }
    None
}

fn note_on(app: &mut App, ctx: &egui::Context, pitch: u8, vel: u8) {
    let Some(t) = app.selected_track else { return };
    if let Ok(mut e) = app.engine.lock() {
        e.live(t, pitch, vel);
    }
    with(ctx, |s| s.sounding.push((t, pitch)));
}

fn notes_off(app: &mut App, ctx: &egui::Context) {
    let v = with(ctx, |s| std::mem::take(&mut s.sounding));
    if let Ok(mut e) = app.engine.lock() {
        for (t, p) in v {
            e.live(t, p, 0);
        }
    }
}

/// Draws the Touch Bar (when shown) and runs what is tapped.
pub fn window(app: &mut App, ctx: &egui::Context) {
    if !is_shown(ctx) {
        return;
    }
    let screen_r = ctx.content_rect();
    let w = W.min(screen_r.width() - 20.0);
    let bar = Rect::from_min_size(pos2(screen_r.center().x - w / 2.0, screen_r.max.y - H - 18.0), vec2(w, H + 8.0));
    let mods = ctx.input(|i| i.modifiers);
    egui::Area::new(egui::Id::new("lg-touchbar-area")).fixed_pos(bar.min).order(egui::Order::Foreground).show(ctx, |ui| {
        ui.set_min_size(bar.size());
        let p = ui.painter();
        p.rect_filled(bar, 8.0, Color32::BLACK);
        let inner = bar.shrink2(vec2(6.0, 4.0));
        // the Control Strip on the right: hide the bar
        let strip = Rect::from_min_max(pos2(inner.max.x - STRIP_W, inner.min.y), inner.max);
        p.vline(strip.min.x - GAP / 2.0, strip.y_range().shrink(4.0), Stroke::new(1.0, Color32::from_gray(0x30)));
        if button(ui, strip, egui::Id::new("tb-strip-hide"), "Hide", false, None).clicked() {
            with(ctx, |s| s.shown = false);
        }
        let main = Rect::from_min_max(inner.min, pos2(strip.min.x - GAP, inner.max.y));
        draw_screen(app, ui, ctx, main, mods);
    });
    // repeating drum pads
    let now = ctx.input(|i| i.time);
    let (rep, due, sounding, div, vel) = with(ctx, |s| (s.repeat && s.screen == Screen::DrumPads, now >= s.next_repeat, s.sounding.clone(), s.repeat_div, s.velocity));
    if rep && due && !sounding.is_empty() {
        let secs = div as f64 / 960.0 * 60.0 / app.tempo().max(1.0);
        if let Ok(mut e) = app.engine.lock() {
            for &(t, p) in &sounding {
                e.live(t, p, 0);
                e.live(t, p, vel);
            }
        }
        with(ctx, |s| s.next_repeat = now + secs);
    }
    if rep {
        ctx.request_repaint();
    }
}

fn draw_screen(app: &mut App, ui: &mut egui::Ui, ctx: &egui::Context, main: Rect, mods: egui::Modifiers) {
    let screen = with(ctx, |s| s.screen);
    let id = egui::Id::new("tb");
    let go = |s: Screen| with(ctx, |st| st.screen = s);
    match screen {
        Screen::Toolbar | Screen::KeyCommands => {
            let m = if screen != Screen::KeyCommands {
                Mods::None
            } else if mods.command {
                Mods::Command
            } else if mods.alt {
                Mods::Option
            } else if mods.ctrl {
                Mods::Control
            } else if mods.shift {
                Mods::Shift
            } else {
                Mods::None
            };
            let first = if screen == Screen::Toolbar { "Smart Controls" } else { "Key Commands" };
            let midi_editor = app.bottom == crate::app::Bottom::PianoRoll;
            let score = midi_editor && crate::score::editor_tab(app, ctx) == crate::score::EditorTab::Score;
            let list: Vec<(&str, &str)> = if m == Mods::None { TRANSPORT.to_vec() } else { modifier_buttons(m, midi_editor && !score, app.bottom == crate::app::Bottom::Mixer, score) };
            let first_r = Rect::from_min_size(main.min, vec2(118.0, main.height()));
            if button(ui, first_r, id.with("first"), first, false, None).clicked() {
                go(if screen == Screen::Toolbar { Screen::SmartControls } else { Screen::Config });
            }
            let rest = Rect::from_min_max(pos2(first_r.max.x + GAP * 2.0, main.min.y), main.max);
            let rest = if m == Mods::None { Rect::from_min_size(rest.min, vec2(rest.width().min(8.0 * 72.0), rest.height())) } else { rest };
            for (k, (r, (label, cmd))) in slots(rest, list.len()).into_iter().zip(list).enumerate() {
                let on = match cmd {
                    "Play or Stop" => app.playing(),
                    "Toggle Cycle Mode" => app.cycle_on(),
                    _ => false,
                };
                if button(ui, r, id.with(("b", k)), label, on, None).on_hover_text(cmd.trim_start_matches("tb: ")).clicked() {
                    run(app, ctx, cmd);
                }
            }
        }
        Screen::Config => {
            let (fifth_name, fifth_screen) = fifth(app);
            let items = [("✕", Screen::Toolbar), ("Smart Controls", Screen::SmartControls), ("Overview", Screen::Overview), ("Key Commands", Screen::KeyCommands), (fifth_name, fifth_screen)];
            let area = Rect::from_min_size(main.min, vec2(main.width().min(5.0 * 130.0), main.height()));
            for (k, (r, (label, to))) in slots(area, 5).into_iter().zip(items).enumerate() {
                if button(ui, r, id.with(("cfg", k)), label, false, None).clicked() {
                    go(to);
                }
            }
        }
        Screen::SmartControls => smart_controls(app, ui, ctx, main),
        Screen::Slider(which) => {
            let close = Rect::from_min_size(main.min, vec2(40.0, main.height()));
            if button(ui, close, id.with("sl-close"), "✕", false, None).clicked() {
                go(Screen::SmartControls);
            }
            let r = Rect::from_min_max(pos2(close.max.x + GAP, main.min.y), main.max);
            match which {
                None => {
                    if let Some(v) = slider(ui, r, id.with("sl-level"), "Level", track_level(app)) {
                        set_track_level(app, v);
                    }
                }
                Some(ci) => {
                    if let Some(v) = crate::smartcontrols::view(app) {
                        let sc = crate::smartcontrols::screen(app, v);
                        let all = crate::smartcontrols::parameters(app, v);
                        if let Some(c) = sc.controls.get(ci) {
                            let cur = crate::smartcontrols::control_value(c, &all).unwrap_or(0.0);
                            if let Some(nv) = slider(ui, r, id.with(("sl-sc", ci)), &c.label.clone(), cur) {
                                crate::smartcontrols::move_control(app, v, ci, nv);
                            }
                        }
                    }
                }
            }
        }
        Screen::Overview => overview(app, ui, ctx, main),
        Screen::Audio => audio(app, ui, ctx, main),
        Screen::Keyboard => keyboard(app, ui, ctx, main),
        Screen::DrumPads => drum_pads(app, ui, ctx, main),
    }
}

/// A button that is a slider while held: tap returns Some(false), a hold-drag sets the value
/// (`set`), the release ends it.
fn hold_button(ui: &mut egui::Ui, ctx: &egui::Context, r: Rect, id: egui::Id, label: &str, key: Option<usize>, value: f32, line: Option<Color32>, set: &mut dyn FnMut(f32)) -> bool {
    let now = ctx.input(|i| i.time);
    let held = with(ctx, |s| s.held.filter(|h| h.0 == key));
    let resp = button(ui, r, id, label, held.is_some(), line);
    if resp.drag_started() || (resp.is_pointer_button_down_on() && held.is_none() && resp.interact_pointer_pos().is_some()) {
        if let Some(pp) = resp.interact_pointer_pos() {
            with(ctx, |s| s.held = Some((key, value, now, pp.x)));
        }
    }
    let mut tapped = false;
    if let Some((_, v0, t0, x0)) = held {
        if let Some(pp) = ctx.input(|i| i.pointer.interact_pos()) {
            if now - t0 > 0.35 || (pp.x - x0).abs() > 4.0 {
                // (the whole bar's width is the slider's range)
                set((v0 + (pp.x - x0) / 400.0).clamp(0.0, 1.0));
            }
        }
        if !ctx.input(|i| i.pointer.any_down()) {
            tapped = now - t0 <= 0.35;
            with(ctx, |s| s.held = None);
        }
    }
    tapped && resp.hovered()
}

fn smart_controls(app: &mut App, ui: &mut egui::Ui, ctx: &egui::Context, main: Rect) {
    let id = egui::Id::new("tb-sc");
    let b0 = Rect::from_min_size(main.min, vec2(110.0, main.height()));
    if button(ui, b0, id.with("cfg"), "Smart Controls", true, None).clicked() {
        with(ctx, |s| s.screen = Screen::Config);
    }
    let lr = Rect::from_min_size(pos2(b0.max.x + GAP, main.min.y), vec2(70.0, main.height()));
    let lv = track_level(app);
    let mut new_level = None;
    if hold_button(ui, ctx, lr, id.with("level"), "Level", None, lv, Some(look::accent()), &mut |v| new_level = Some(v)) {
        with(ctx, |s| s.screen = Screen::Slider(None));
    }
    if let Some(v) = new_level {
        set_track_level(app, v);
    }
    let Some(v) = crate::smartcontrols::view(app) else { return };
    let sc = crate::smartcontrols::screen(app, v);
    let all = crate::smartcontrols::parameters(app, v);
    let rest = Rect::from_min_max(pos2(lr.max.x + GAP * 2.0, main.min.y), main.max);
    let n = sc.controls.len().min(12);
    let mut moves: Vec<(usize, f32)> = Vec::new();
    let mut open: Option<usize> = None;
    for (ci, r) in slots(rest, n).into_iter().enumerate() {
        let c = &sc.controls[ci];
        let cur = crate::smartcontrols::control_value(c, &all).unwrap_or(0.0);
        let label = if c.label.is_empty() { format!("Control {}", ci + 1) } else { c.label.clone() };
        match c.kind {
            crate::smartcontrols::Kind::Knob => {
                if hold_button(ui, ctx, r, id.with(("k", ci)), &label, Some(ci), cur, Some(look::accent()), &mut |nv| moves.push((ci, nv))) {
                    open = Some(ci);
                }
            }
            crate::smartcontrols::Kind::Button => {
                if button(ui, r, id.with(("b", ci)), &label, cur > 0.5, None).clicked() {
                    moves.push((ci, if cur > 0.5 { 0.0 } else { 1.0 }));
                }
            }
        }
    }
    for (ci, nv) in moves {
        crate::smartcontrols::move_control(app, v, ci, nv);
    }
    if let Some(ci) = open {
        with(ctx, |s| s.screen = Screen::Slider(Some(ci)));
    }
}

fn overview(app: &mut App, ui: &mut egui::Ui, ctx: &egui::Context, main: Rect) {
    let id = egui::Id::new("tb-ov");
    let b0 = Rect::from_min_size(main.min, vec2(80.0, main.height()));
    if button(ui, b0, id.with("back"), "Overview", true, None).clicked() {
        with(ctx, |s| s.screen = Screen::Config);
    }
    let r = Rect::from_min_max(pos2(b0.max.x + GAP, main.min.y), main.max);
    let Some(pr) = app.project.as_ref() else { return };
    let bar = app.bar_ticks().max(1) as f32;
    let end = pr.tracks.iter().flat_map(|t| t.regions.iter()).map(|g| g.start + g.length).max().unwrap_or(0).max(bar as u32 * 16) as f32;
    let n = pr.tracks.len().max(1);
    let x_of = |tick: f32| r.min.x + r.width() * tick / end;
    let p = ui.painter();
    p.rect_filled(r, 4.0, Color32::from_gray(0x16));
    let lane_h = (r.height() / n as f32).min(4.0);
    for (k, t) in pr.tracks.iter().enumerate() {
        let y = r.min.y + 1.0 + k as f32 * lane_h;
        let col = look::region_color(t.kind);
        for g in &t.regions {
            p.hline(x_of(g.start as f32)..=x_of((g.start + g.length) as f32).max(x_of(g.start as f32) + 1.0), y, Stroke::new(lane_h.max(1.0) * 0.8, col));
        }
    }
    // the visible area (the Tracks area's width at its zoom) and the playhead
    let vis_bars = ((ctx.content_rect().width() - 360.0) / app.bar_w.max(1.0)).max(1.0);
    let vr = Rect::from_min_max(pos2(x_of(app.scroll_x * bar), r.min.y), pos2(x_of((app.scroll_x + vis_bars) * bar).min(r.max.x), r.max.y));
    p.rect_stroke(vr, 2.0, Stroke::new(1.5, Color32::from_gray(0xd0)), egui::StrokeKind::Inside);
    let px = x_of(app.position() as f32);
    p.vline(px, r.y_range(), Stroke::new(1.5, Color32::WHITE));
    let resp = ui.interact(r, id.with("area"), Sense::click_and_drag());
    if let Some(pp) = resp.interact_pointer_pos().filter(|_| resp.dragged() || resp.clicked()) {
        let grab_line = ui.data_mut(|d| {
            let k = id.with("line");
            if resp.drag_started() || resp.clicked() {
                d.insert_temp(k, (pp.x - px).abs() < 6.0 && !vr.contains(pp) || (pp.x - px).abs() < 3.0);
            }
            d.get_temp::<bool>(k).unwrap_or(false)
        });
        let tick = ((pp.x - r.min.x) / r.width() * end).max(0.0);
        if grab_line {
            app.locate(tick as f64);
        } else {
            app.scroll_x = (tick / bar - vis_bars / 2.0).max(0.0);
        }
    }
}

fn audio(app: &mut App, ui: &mut egui::Ui, ctx: &egui::Context, main: Rect) {
    let id = egui::Id::new("tb-au");
    let close = Rect::from_min_size(main.min, vec2(40.0, main.height()));
    if button(ui, close, id.with("close"), "✕", false, None).clicked() {
        with(ctx, |s| s.screen = Screen::Config);
    }
    let Some(t) = app.selected_track else { return };
    let ir = Rect::from_min_size(pos2(close.max.x + GAP, main.min.y), vec2(90.0, main.height()));
    let sel = app.rec.inputs.get(&t).copied().unwrap_or_default();
    let stereo = app.project.as_ref().and_then(|p| p.tracks.get(t)).is_some_and(|tr| tr.extra.set.strip.format == lg_core::trackmix::InputFormat::Stereo);
    let resp = button(ui, ir, id.with("input"), &format!("Input {}", if stereo { "∞" } else { "○" }), false, None);
    egui::Popup::menu(&resp).show_fit(|ui| {
        for (label, st) in [("Mono", false), ("Stereo", true)] {
            if ui.selectable_label(st == stereo, label).clicked() {
                if let Some(tr) = app.project.as_mut().and_then(|p| p.tracks.get_mut(t)) {
                    tr.extra.set.strip.format = if st { lg_core::trackmix::InputFormat::Stereo } else { lg_core::trackmix::InputFormat::Mono };
                }
                app.dirty = true;
            }
        }
        ui.separator();
        for (k, s) in crate::recording::InputSel::ALL.into_iter().enumerate() {
            if ui.selectable_label(s == sel, ["Input 1", "Input 2", "Input 1-2"][k]).clicked() {
                app.rec.inputs.insert(t, s);
            }
        }
    });
    let rest = Rect::from_min_max(pos2(ir.max.x + GAP, main.min.y), main.max);
    let parts = slots(rest, 4);
    let gain = app.project.as_ref().and_then(|p| p.tracks.get(t)).map_or(0.0, |tr| tr.extra.set.strip.input_gain);
    if let Some(v) = slider(ui, parts[0], id.with("gain"), "Gain", (gain + 12.0) / 24.0) {
        if let Some(tr) = app.project.as_mut().and_then(|p| p.tracks.get_mut(t)) {
            tr.extra.set.strip.input_gain = (v * 24.0 - 12.0).round();
        }
        app.dirty = true;
    }
    let armed = app.armed.contains(&t);
    if button(ui, parts[1], id.with("arm"), "Record Enable", armed, None).clicked() {
        if armed { app.armed.remove(&t) } else { app.armed.insert(t) };
    }
    let mon = app.monitoring.contains(&t);
    if button(ui, parts[2], id.with("mon"), "Input Monitoring", mon, None).clicked() {
        if mon { app.monitoring.remove(&t) } else { app.monitoring.insert(t) };
    }
    if let Some(v) = slider(ui, parts[3], id.with("level"), "Level", track_level(app)) {
        set_track_level(app, v);
    }
}

fn keyboard(app: &mut App, ui: &mut egui::Ui, ctx: &egui::Context, main: Rect) {
    let id = egui::Id::new("tb-kb");
    let close = Rect::from_min_size(main.min, vec2(40.0, main.height()));
    if button(ui, close, id.with("close"), "✕", false, None).clicked() {
        with(ctx, |s| s.screen = Screen::Config);
    }
    let (oct, scale) = with(ctx, |s| (s.octave, s.scale));
    let dn = Rect::from_min_size(pos2(close.max.x + GAP, main.min.y), vec2(34.0, main.height()));
    let up = Rect::from_min_size(pos2(dn.max.x + 2.0, main.min.y), vec2(34.0, main.height()));
    if button(ui, dn, id.with("dn"), "◀", false, None).on_hover_text("Keyboard Octave Down").clicked() {
        with(ctx, |s| s.octave = (s.octave - 1).max(-2));
    }
    if button(ui, up, id.with("up"), "▶", false, None).on_hover_text("Keyboard Octave Up").clicked() {
        with(ctx, |s| s.octave = (s.octave + 1).min(7));
    }
    let sr = Rect::from_min_size(pos2(up.max.x + GAP, main.min.y), vec2(70.0, main.height()));
    let sresp = button(ui, sr, id.with("scale"), "Scale", scale.is_some(), None);
    egui::Popup::menu(&sresp).show_fit(|ui| {
        if ui.selectable_label(scale.is_none(), "Off").clicked() {
            with(ctx, |s| s.scale = None);
        }
        ui.separator();
        let (root, mode) = scale.unwrap_or((0, 0));
        ui.menu_button_fit(format!("Root: {}", crate::stepinsp::KEYS[root as usize % 12]), |ui| {
            for (i, k) in crate::stepinsp::KEYS.iter().enumerate() {
                if ui.selectable_label(scale.is_some() && i == root as usize, *k).clicked() {
                    with(ctx, |s| s.scale = Some((i as u8, mode)));
                }
            }
        });
        for (i, (name, _)) in crate::stepinsp::SCALES.iter().enumerate() {
            if ui.selectable_label(scale.is_some_and(|x| x.1 == i), *name).clicked() {
                with(ctx, |s| s.scale = Some((root, i)));
            }
        }
    });
    let kr = Rect::from_min_max(pos2(sr.max.x + GAP, main.min.y), main.max);
    let n = ((kr.width() / 28.0) as usize).max(8);
    let notes = keyboard_notes(oct, scale, n);
    let down = ctx.input(|i| i.pointer.primary_down());
    let mut pressed = None;
    for (k, r) in slots(kr, notes.len()).into_iter().enumerate() {
        let p = notes[k];
        let black = matches!(p % 12, 1 | 3 | 6 | 8 | 10);
        let resp = ui.interact(r, id.with(("key", p)), Sense::click_and_drag());
        let held = down && resp.contains_pointer();
        let fill = if held { look::accent() } else if black { Color32::from_gray(0x22) } else { Color32::from_gray(0xd8) };
        ui.painter().rect_filled(r, 4.0, fill);
        if p % 12 == 0 {
            ui.painter().text(pos2(r.center().x, r.max.y - 7.0), Align2::CENTER_CENTER, crate::app::note_name(p), look::regular(9.0), if black || held { Color32::WHITE } else { Color32::from_gray(0x40) });
        }
        if held {
            pressed = Some(p);
        }
    }
    let sounding: Vec<u8> = with(ctx, |s| s.sounding.iter().map(|x| x.1).collect());
    if pressed.map(|p| vec![p]).unwrap_or_default() != sounding {
        notes_off(app, ctx);
        if let Some(p) = pressed {
            note_on(app, ctx, p, 100);
        }
    }
}

fn drum_pads(app: &mut App, ui: &mut egui::Ui, ctx: &egui::Context, main: Rect) {
    let id = egui::Id::new("tb-dp");
    let close = Rect::from_min_size(main.min, vec2(40.0, main.height()));
    if button(ui, close, id.with("close"), "✕", false, None).clicked() {
        with(ctx, |s| s.screen = Screen::Config);
    }
    let (bank, repeat, div, vel) = with(ctx, |s| (s.bank, s.repeat, s.repeat_div, s.velocity));
    let br = Rect::from_min_size(pos2(close.max.x + GAP, main.min.y), vec2(60.0, main.height()));
    if button(ui, br, id.with("banks"), &format!("Bank {}", bank + 1), false, None).on_hover_text("Banks").clicked() {
        with(ctx, |s| s.bank = (s.bank + 1) % 3);
    }
    let rr = Rect::from_min_size(pos2(br.max.x + GAP, main.min.y), vec2(64.0, main.height()));
    if button(ui, rr, id.with("repeat"), "Repeat", repeat, None).clicked() {
        with(ctx, |s| s.repeat = !s.repeat);
    }
    let mut x = rr.max.x + GAP;
    if repeat {
        // the note division slider: 1/4 … 1/32
        const DIVS: [(u32, &str); 4] = [(960, "1/4"), (480, "1/8"), (240, "1/16"), (120, "1/32")];
        let dr = Rect::from_min_size(pos2(x, main.min.y), vec2(170.0, main.height()));
        let k = DIVS.iter().position(|d| d.0 == div).unwrap_or(2);
        if let Some(v) = slider(ui, dr, id.with("div"), DIVS[k].1, k as f32 / 3.0) {
            with(ctx, |s| s.repeat_div = DIVS[(v * 3.0).round() as usize].0);
        }
        x = dr.max.x + GAP;
    }
    let vr = Rect::from_min_size(pos2(x, main.min.y), vec2(160.0, main.height()));
    if let Some(v) = slider(ui, vr, id.with("vel"), &format!("Vel {vel}"), vel as f32 / 127.0) {
        with(ctx, |s| s.velocity = (v * 126.0 + 1.0).round() as u8);
    }
    let pr = Rect::from_min_max(pos2(vr.max.x + GAP, main.min.y), main.max);
    let pads = bank_pads(bank);
    let n = ((pr.width() / 44.0) as usize).clamp(4, pads.len());
    let down = ctx.input(|i| i.pointer.primary_down());
    let mut pressed = None;
    for (k, r) in slots(pr, n).into_iter().enumerate() {
        let p = pads[k];
        let resp = ui.interact(r, id.with(("pad", p)), Sense::click_and_drag());
        let held = down && resp.contains_pointer();
        let name = crate::stepseq::drum_name(p).map_or_else(|| crate::app::note_name(p), str::to_string);
        ui.painter().rect_filled(r, 5.0, if held { look::accent() } else { crate::stepseq::kit_color(&name).gamma_multiply(0.75) });
        ui.painter().text(r.center(), Align2::CENTER_CENTER, &name, look::regular(10.0), Color32::WHITE);
        if held {
            pressed = Some(p);
        }
    }
    let sounding: Vec<u8> = with(ctx, |s| s.sounding.iter().map(|x| x.1).collect());
    if pressed.map(|p| vec![p]).unwrap_or_default() != sounding {
        notes_off(app, ctx);
        if let Some(p) = pressed {
            note_on(app, ctx, p, vel);
            let now = ctx.input(|i| i.time);
            let secs = div as f64 / 960.0 * 60.0 / app.tempo().max(1.0);
            with(ctx, |s| s.next_repeat = now + secs);
        }
    }
}

/// Add Drummer Track: a Drummer track right below the selected track (at the end without one),
/// one undo step.
pub fn add_drummer_below(app: &mut App) {
    let sel = app.selected_track;
    app.new_drummer();
    let n = app.project.as_ref().map_or(0, |p| p.tracks.len()).saturating_sub(1);
    let Some(t) = sel.filter(|&t| n > t + 1) else { return };
    let rows = crate::trackarea::rows(app);
    let Some(r) = rows.iter().position(|r| r.t == t + 1) else { return };
    let steps = app.undo.len();
    crate::trackarea::move_track(app, n, r);
    // (the move is part of adding the track: undo takes both back at once)
    if app.undo.len() > steps {
        app.undo.truncate(steps);
    }
    crate::celltakes::shift_cells(&mut app.live_loops, t);
    app.selected_track = Some(t + 1);
    app.selected_region = Some((t + 1, 0));
}

#[cfg(test)]
mod tests {
    #[test]
    fn add_drummer_goes_below_the_selected_track() {
        let mut app = crate::tm::test_app();
        let n = app.project.as_ref().unwrap().tracks.len();
        assert!(n >= 2);
        app.selected_track = Some(0);
        let undo = app.undo.len();
        super::add_drummer_below(&mut app);
        let p = app.project.as_ref().unwrap();
        assert_eq!(p.tracks.len(), n + 1);
        assert_eq!(p.tracks[1].kind, lg_core::TrackKind::Drummer);
        assert_eq!(app.selected_track, Some(1));
        assert_eq!(app.undo.len(), undo + 1);
    }

    use super::*;

    #[test]
    fn every_button_runs_a_command() {
        let mut app = crate::tm::test_app();
        let ctx = egui::Context::default();
        let mut names: Vec<&str> = TRANSPORT.iter().map(|b| b.1).collect();
        for m in [Mods::Command, Mods::Option, Mods::Control, Mods::Shift] {
            for (mi, sc) in [(false, false), (true, false), (false, true)] {
                for ed in [false, true] {
                    names.extend(modifier_buttons(m, ed, mi, sc).into_iter().map(|b| b.1));
                }
            }
        }
        names.sort();
        names.dedup();
        // (the Score's two need the Score Editor shown)
        let missing: Vec<&str> = names.into_iter().filter(|n| !n.contains("Instrument Names") && !n.contains("Page Rulers")).filter(|n| !run(&mut app, &ctx, n)).collect();
        assert!(missing.is_empty(), "not handled: {missing:?}");
    }

    #[test]
    fn keyboard_and_pads() {
        assert_eq!(keyboard_notes(3, None, 3), [60, 61, 62]);
        assert_eq!(keyboard_notes(3, Some((0, 0)), 4), [60, 62, 64, 65]);
        assert_eq!(bank_pads(0)[0], 36);
        assert_eq!(bank_pads(2).len(), 16);
    }

    #[test]
    fn fifth_button_follows_track_type() {
        let mut app = crate::tm::test_app();
        let kinds: Vec<lg_core::TrackKind> = app.project.as_ref().unwrap().tracks.iter().map(|t| t.kind).collect();
        if let Some(a) = kinds.iter().position(|k| *k == lg_core::TrackKind::Audio) {
            app.selected_track = Some(a);
            assert_eq!(fifth(&app).0, "Audio");
        }
        if let Some(d) = kinds.iter().position(|k| *k == lg_core::TrackKind::Drummer) {
            app.selected_track = Some(d);
            assert_eq!(fifth(&app).0, "Drum Pads");
        }
    }
}
