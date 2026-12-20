//! LG_SNAP=/path.png (checks and screenshots): draw a few frames, save the window as a PNG,
//! quit. LG_SELECT="track region" selects a region first; LG_MIXER=1 shows the Mixer;
//! LG_EDITOR=roll the Piano Roll.

use crate::app;

pub struct Snap {
    app: app::App,
    frames: u32,
    /// LG_SCRIPT's steps, one batch of events per frame.
    script: std::collections::VecDeque<(egui::Modifiers, Vec<egui::Event>)>,
    shot: bool,
    /// LG_AUDIO_TRACE_PLAY: when playback started.
    started: Option<std::time::Instant>,
    edits: u32,
    trace_frames: u32,
}

impl Snap {
    pub fn new(app: app::App) -> Snap {
        let script = std::env::var("LG_SCRIPT").map(|s| parse_script(&s)).unwrap_or_default();
        Snap { app, frames: 0, script, shot: false, started: None, edits: 0, trace_frames: 0 }
    }
}

/// LG_SCRIPT="click x y; dclick x y; down x y; up x y; scroll x y dx dy; altdrag x y x2 y2; drag x y x2 y2; key Space; key cmd+Z;
/// wait" (points in the window): each step becomes a few frames of events.
fn parse_script(s: &str) -> std::collections::VecDeque<(egui::Modifiers, Vec<egui::Event>)> {
    use egui::{Event, Key, Modifiers, PointerButton, Pos2};
    let mut out: std::collections::VecDeque<(Modifiers, Vec<Event>)> = std::collections::VecDeque::new();
    let button = |pos: Pos2, pressed: bool, m: Modifiers| Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: m };
    for step in s.split(';').map(str::trim).filter(|x| !x.is_empty()) {
        let mut it = step.splitn(2, ' ');
        let cmd = it.next().unwrap_or("");
        let rest = it.next().unwrap_or("").trim();
        let n: Vec<f32> = rest.split_whitespace().filter_map(|x| x.parse().ok()).collect();
        match (cmd, n.as_slice()) {
            ("click", [x, y]) | ("dclick", [x, y]) | ("shiftclick", [x, y]) | ("ctrlclick", [x, y]) => {
                let p = Pos2::new(*x, *y);
                let m = if cmd == "shiftclick" { Modifiers::SHIFT } else if cmd == "ctrlclick" { Modifiers::COMMAND | Modifiers::CTRL } else { Modifiers::NONE };
                out.push_back((m, vec![Event::PointerMoved(p)]));
                for _ in 0..if cmd == "dclick" { 2 } else { 1 } {
                    out.push_back((m, vec![button(p, true, m)]));
                    out.push_back((m, vec![button(p, false, m)]));
                }
                out.push_back((Modifiers::NONE, vec![]));
            }
            ("rclick", [x, y]) => {
                // a secondary click (context menus)
                let p = Pos2::new(*x, *y);
                let rb = |pressed| Event::PointerButton { pos: p, button: PointerButton::Secondary, pressed, modifiers: Modifiers::NONE };
                out.push_back((Modifiers::NONE, vec![Event::PointerMoved(p)]));
                out.push_back((Modifiers::NONE, vec![rb(true)]));
                out.push_back((Modifiers::NONE, vec![rb(false)]));
                out.push_back((Modifiers::NONE, vec![]));
            }
            // "down x y" / "up x y": a press held over the next steps, then let go (press animations)
            ("down", [x, y]) => {
                let p = Pos2::new(*x, *y);
                out.push_back((Modifiers::NONE, vec![Event::PointerMoved(p)]));
                out.push_back((Modifiers::NONE, vec![button(p, true, Modifiers::NONE)]));
            }
            ("up", [x, y]) => out.push_back((Modifiers::NONE, vec![button(Pos2::new(*x, *y), false, Modifiers::NONE)])),
            ("move", [x, y]) => out.push_back((Modifiers::NONE, vec![Event::PointerMoved(Pos2::new(*x, *y))])),
            ("drag", [x, y, x2, y2]) | ("altdrag", [x, y, x2, y2]) => {
                let m = if cmd == "altdrag" { Modifiers::ALT } else { Modifiers::NONE };
                let (a, b) = (Pos2::new(*x, *y), Pos2::new(*x2, *y2));
                out.push_back((m, vec![Event::PointerMoved(a)]));
                out.push_back((m, vec![button(a, true, m)]));
                for k in 1..=8 {
                    out.push_back((m, vec![Event::PointerMoved(a + (b - a) * (k as f32 / 8.0))]));
                }
                out.push_back((m, vec![button(b, false, m)]));
                out.push_back((Modifiers::NONE, vec![]));
            }
            ("key", _) => {
                let (mods, name) = match rest.rsplit_once('+') {
                    Some((m, k)) => (if m.contains("cmd") || m.contains("ctrl") { Modifiers::COMMAND | Modifiers::CTRL } else { Modifiers::NONE } | if m.contains("shift") { Modifiers::SHIFT } else { Modifiers::NONE } | if m.contains("alt") { Modifiers::ALT } else { Modifiers::NONE }, k),
                    None => (Modifiers::NONE, rest),
                };
                if let Some(key) = Key::from_name(name) {
                    out.push_back((mods, vec![Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers: mods }]));
                    out.push_back((mods, vec![Event::Key { key, physical_key: None, pressed: false, repeat: false, modifiers: mods }]));
                }
            }
            // "type 96": text typed into the focused field
            ("scroll", [x, y, dx, dy]) => {
                // a two-finger scroll of (dx, dy) points over (x, y), in a few steps
                out.push_back((Modifiers::NONE, vec![Event::PointerMoved(Pos2::new(*x, *y))]));
                for _ in 0..4 {
                    out.push_back((Modifiers::NONE, vec![Event::MouseWheel { unit: egui::MouseWheelUnit::Point, delta: egui::vec2(*dx / 4.0, *dy / 4.0), phase: egui::TouchPhase::Move, modifiers: Modifiers::NONE, source: egui::MouseWheelSource::Trackpad }]));
                }
            }
            ("type", _) => out.push_back((Modifiers::NONE, vec![Event::Text(rest.to_string())])),
            // what egui-winit sends for ⌘C (always) and ⌘V with no text on the system clipboard
            // (only the V key's release)
            ("copyev", _) => out.push_back((Modifiers::COMMAND | Modifiers::CTRL, vec![Event::Copy])),
            ("pastebare", _) => {
                let m = Modifiers::COMMAND | Modifiers::CTRL;
                out.push_back((m, vec![Event::Key { key: Key::V, physical_key: None, pressed: false, repeat: false, modifiers: m }]));
                out.push_back((Modifiers::NONE, vec![]));
            }
            _ => out.push_back((Modifiers::NONE, vec![])),
        }
    }
    out
}

impl Snap {
    /// LG_AUDIO_TRACE_PLAY=secs: plays once the project is open, quits after `secs`
    /// (audiotrace.rs; headless measurements).
    fn trace_play(&mut self, ctx: &egui::Context) {
        let Some(secs) = std::env::var("LG_AUDIO_TRACE_PLAY").ok().and_then(|v| v.trim().parse::<f64>().ok()) else { return };
        if self.app.project.is_none() {
            return;
        }
        self.trace_frames += 1;
        // (a few frames in, so the project's engine state is in)
        if self.trace_frames == 30 && !self.app.playing() {
            eprintln!("audio-trace: play");
            self.app.play_stop();
            self.started = Some(std::time::Instant::now());
        }
        // LG_AUDIO_TRACE_EDIT=secs: an edit (after_edit: the engine reloaded) that often while playing
        if let (Some(t), Some(k)) = (self.started, std::env::var("LG_AUDIO_TRACE_EDIT").ok().and_then(|v| v.trim().parse::<f64>().ok())) {
            let n = (t.elapsed().as_secs_f64() / k) as u32;
            if n > self.edits {
                self.edits = n;
                // LG_AUDIO_TRACE_SWAP=1: each edit also changes the first instrument track's
                // instrument (Alchemy and Retro Synth in turn)
                if std::env::var_os("LG_AUDIO_TRACE_SWAP").is_some()
                    && let Some(i) = self.app.project.as_ref().and_then(|p| p.tracks.iter().position(|t| t.kind == lg_core::TrackKind::Instrument))
                {
                    self.app.instrument_choice.insert(i, if n % 2 == 1 { "Alchemy" } else { "Retro Synth" }.into());
                }
                let t0 = std::time::Instant::now();
                self.app.after_edit();
                eprintln!("audio-trace: edit {n}: after_edit {:.1} ms", t0.elapsed().as_secs_f64() * 1e3);
            }
        }
        // (an overload stopped playback: on again, the trace counts it)
        if self.started.is_some() && self.trace_frames % 30 == 0 && !self.app.playing() {
            eprintln!("audio-trace: playback had stopped; playing again");
            self.app.play_stop();
        }
        if let Some(t) = self.started
            && t.elapsed().as_secs_f64() >= secs
        {
            let [b, l, w, c, o, owed] = crate::audiotrace::totals();
            eprintln!("audio-trace: done after {secs} s: blocks {b} late {l} max lock wait {:.2} ms late callbacks {c} overloads {o} max owed {:.1} ms", w as f64 / 1e3, owed as f64 / 1e3);
            std::process::exit(0);
        }
        ctx.request_repaint();
    }
}

impl eframe::App for Snap {
    fn raw_input_hook(&mut self, ctx: &egui::Context, raw: &mut egui::RawInput) {
        if self.frames >= 3 {
            if let Some((m, ev)) = self.script.pop_front() {
                raw.events.push(egui::Event::ModifiersChanged(m));
                raw.events.extend(ev);
            }
        }
        // (the app's own: Tab kept from egui's focus, focus left by a click dropped, right-button
        // gestures; this wrapper is always in front of it, and without this the running app never
        // had them, only the checks that call the app directly, issue 5)
        eframe::App::raw_input_hook(&mut self.app, ctx, raw);
    }

    fn clear_color(&self, v: &egui::Visuals) -> [f32; 4] {
        eframe::App::clear_color(&self.app, v)
    }

    // (quitting: the app keeps its window layout; this wrapper is always in front of it)
    fn on_exit(&mut self) {
        eframe::App::on_exit(&mut self.app);
    }

    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        let t0 = std::time::Instant::now();
        eframe::App::ui(&mut self.app, ui, frame);
        if crate::audiotrace::on() {
            crate::audiotrace::frame(t0.elapsed());
            self.trace_play(ui.ctx());
        }
        let Some(out) = std::env::var_os("LG_SNAP") else { return };
        self.frames += 1;
        let ctx = ui.ctx().clone();
        // LG_FRAMELOG=1: each frame's time and the zooms (smoothness checks)
        if std::env::var_os("LG_FRAMELOG").is_some() {
            eprintln!("frame {} dt {:.4} bar_w {:.3} v_zoom {:.4} scroll_x {:.4}", self.frames, ctx.input(|i| i.unstable_dt), self.app.bar_w, self.app.ta.v_zoom, self.app.scroll_x);
        }
        // LG_CURSOR_LOG=1: the pointer shape each frame (where the pointer is), for pointer checks
        if std::env::var_os("LG_CURSOR_LOG").is_some() {
            eprintln!("cursor {:?} at {:?}", ctx.output(|o| o.cursor_icon), ctx.input(|i| i.pointer.hover_pos()));
        }
        if self.frames == 1 {
            // (egui's "widget ID used twice" warnings, as debug builds show them)
            ctx.options_mut(|o| o.warn_on_id_clash = true);
        }
        if self.frames == 2 {
            // LG_TRACKS="Steel String Acoustic:i;Lead Vocal:a": empty tracks added (i instrument,
            // a audio, d drummer), to check the track icons
            if let (Ok(v), Some(p)) = (std::env::var("LG_TRACKS"), self.app.project.as_mut()) {
                for (name, k) in v.split(';').filter_map(|x| x.trim().rsplit_once(':')) {
                    let kind = match k {
                        "a" => lg_core::TrackKind::Audio,
                        "d" => lg_core::TrackKind::Drummer,
                        _ => lg_core::TrackKind::Instrument,
                    };
                    p.tracks.push(lg_core::Track::new(name, kind));
                }
                self.app.after_edit();
            }
            // LG_IMPORT=/path.wav: the file imported at the playhead (an audio region to check)
            if let Ok(f) = std::env::var("LG_IMPORT") {
                self.app.import_file(std::path::Path::new(&f));
            }
            // LG_CHORD_TEXT="Dm Bb F C ...": one chord per bar on the Chord track; LG_PLAYER_TRACKS="bass;keys":
            // Bass / Keyboard Player tracks (as File > New Track), made over those chords
            if let Ok(t) = std::env::var("LG_CHORD_TEXT") {
                self.app.chord_text = t;
            }
            if let Ok(v) = std::env::var("LG_PLAYER_TRACKS") {
                for k in v.split(';').map(str::trim).filter(|k| !k.is_empty()) {
                    crate::players::new_track(&mut self.app, k == "keys");
                }
            }
            // LG_EDITOR_H=560: the bottom editor's height in points
            if let Some(h) = std::env::var("LG_EDITOR_H").ok().and_then(|v| v.trim().parse::<f32>().ok()) {
                self.app.editor_h = h;
            }
            if let Ok(s) = std::env::var("LG_SELECT") {
                let v: Vec<usize> = s.split_whitespace().filter_map(|x| x.parse().ok()).collect();
                if let [t, r] = v[..] {
                    self.app.selected_track = Some(t);
                    self.app.selected_region = Some((t, r));
                    self.app.center_roll(t, r);
                }
            }
            // LG_SETTINGS="General/Editing": the Settings window on that tab
            if let Ok(s) = std::env::var("LG_SETTINGS") {
                let (t, sub) = s.split_once('/').unwrap_or((s.as_str(), ""));
                self.app.settings_tab = t.to_string();
                self.app.settings_sub = sub.to_string();
                self.app.show_settings = true;
            }
            // LG_EDITOR=score|stepseq: that editor for the selected region; LG_SEND=1: track 1
            // sends to Bus 1 (an aux with a reverb), to check the Mixer
            match std::env::var("LG_EDITOR").as_deref() {
                Ok("score") => {
                    crate::score::set_editor_tab(&ctx, crate::score::EditorTab::Score);
                    self.app.bottom = app::Bottom::PianoRoll;
                }
                Ok("stepseq") => {
                    if let Some((t, r)) = self.app.selected_region {
                        crate::stepseq::convert_to_pattern(&mut self.app, &ctx, t, r);
                    }
                    self.app.bottom = app::Bottom::PianoRoll;
                }
                Ok("roll") => self.app.bottom = app::Bottom::PianoRoll,
                // (a MIDI region's Smart Tempo Editor, stmidi.rs)
                Ok("smarttempo") => {
                    crate::score::set_editor_tab(&ctx, crate::score::EditorTab::SmartTempo);
                    self.app.bottom = app::Bottom::PianoRoll;
                }
                _ => {}
            }
            // LG_CMDS="Page View|Stems: up": key commands run by name (the editors' checks)
            if let Ok(c) = std::env::var("LG_CMDS") {
                for n in c.split('|') {
                    self.app.key_command(&ctx, n.trim());
                }
            }
            // LG_MIDI="lane,collapse,scale,handles,labels": the Piano Roll's views; "all": every note selected
            if let Ok(v) = std::env::var("LG_MIDI") {
                let m = &mut self.app.midi;
                m.velocity_lane = v.contains("lane");
                m.collapse = v.contains("collapse");
                m.scale_guides = v.contains("scale");
                m.time_handles = v.contains("handles");
                m.note_labels = v.contains("labels");
                // (Bramble's: "ghosts", "ghosttracks", "lanes2": ghost notes, two more MIDI Draw lanes)
                self.app.rx.ghosts = v.contains("ghost");
                self.app.rx.ghosts_all = v.contains("ghosttracks");
                if v.contains("lanes2") {
                    self.app.rx.lanes = vec![Some((0xB0, 1)), Some((0xE0, 0))];
                }
                if v.contains("all") {
                    let n = self.app.selected_region.and_then(|(t, r)| self.app.project.as_ref()?.tracks.get(t)?.regions.get(r).map(|x| x.notes.len())).unwrap_or(0);
                    self.app.selected_notes = (0..n).collect();
                }
            }
            // LG_ROLL="bar_w scroll": the Piano Roll's zoom (a bar's width) and scroll (bars)
            if let Ok(v) = std::env::var("LG_ROLL") {
                let v: Vec<f32> = v.split_whitespace().filter_map(|x| x.parse().ok()).collect();
                if let [w, sx] = v[..] {
                    self.app.roll_bar_w = w;
                    self.app.roll_scroll_x = sx;
                }
            }
            if std::env::var_os("LG_SEND").is_some() {
                self.app.add_send(1, 0);
                self.app.add_send(2, 0);
            }
            // LG_BAR_W=30: the Tracks area's zoom (a bar's width, points); LG_TAKES_OPEN=1: every
            // take folder opened (the take-lane layout checks)
            if let Some(w) = std::env::var("LG_BAR_W").ok().and_then(|v| v.parse::<f32>().ok()) {
                self.app.bar_w = w;
            }
            if std::env::var_os("LG_TAKES_OPEN").is_some() {
                if let Some(p) = self.app.project.as_mut() {
                    for f in &mut p.takes {
                        f.expanded = true;
                    }
                }
            }
            // LG_HEADER_W=265: the track header column's width (the header row's checks)
            if let Some(w) = std::env::var("LG_HEADER_W").ok().and_then(|v| v.parse::<f32>().ok()) {
                self.app.header_w = w;
            }
            if std::env::var_os("LG_MIXER").is_some() {
                self.app.bottom = app::Bottom::Mixer;
            }
            // LG_MIXER_H=155: the Mixer pane's height (Logic's min / default / max checks)
            if let Some(h) = std::env::var("LG_MIXER_H").ok().and_then(|v| v.parse::<f32>().ok()) {
                self.app.mixer_h = h;
            }
            // LG_END=3: the Project End at bar 3 (the end checks)
            if let (Ok(v), Some(p)) = (std::env::var("LG_END"), self.app.project.as_mut()) {
                if let Ok(bar) = v.trim().parse::<u32>() {
                    p.end = Some(bar.saturating_sub(1).max(1) * lg_core::project::bar_ticks(p.signature));
                }
            }
            // LG_CMD="Show/Hide Toolbar;Recall Screenset 2": commands run by their Logic names
            if let Ok(v) = std::env::var("LG_CMD") {
                for c in v.split(';').map(str::trim).filter(|c| !c.is_empty()) {
                    self.app.command(&ctx, c);
                }
            }
        }
        // LG_PUMP=n (no sound device in checks): the engine renders n × 64 frames each frame, a
        // stand-in clock so playback moves (the Project End check)
        if let Some(n) = std::env::var("LG_PUMP").ok().and_then(|v| v.trim().parse::<usize>().ok()) {
            let mut buf = vec![0.0f32; 128];
            let mut e = self.app.engine.lock().unwrap_or_else(|e| e.into_inner());
            for _ in 0..n {
                e.render(&mut buf);
            }
        }
        if self.frames >= 8 && self.script.is_empty() && !crate::flex::busy(&self.app) && !self.shot {
            self.shot = true;
            if std::env::var_os("LG_DEBUG").is_some() {
                if let Some(p) = &self.app.project {
                    for t in &p.tracks {
                        eprintln!("track {:?}: {:?}", t.name, t.regions.iter().map(|r| (r.start, r.length, r.notes.len())).collect::<Vec<_>>());
                    }
                }
                // (the Piano Roll's notes and time axis: click-accuracy checks)
                if let Some((t, r)) = self.app.selected_region {
                    if let Some(rg) = p_notes(&self.app, t, r) {
                        eprintln!("notes {:?}", rg.iter().map(|n| (n.pos, n.len, n.pitch)).collect::<Vec<_>>());
                    }
                }
                eprintln!("roll axis {:?} tool {:?}", ctx.data(|d| d.get_temp::<crate::rolltools::Axis>(egui::Id::unique("roll-axis"))), self.app.roll_tool);
                if let Some(p) = &self.app.project {
                    eprintln!("tracks {:?}", p.tracks.iter().map(|t| (t.name.as_str(), t.mute, t.solo)).collect::<Vec<_>>());
                }
                eprintln!("track selection {:?} focused {:?} armed {:?}", crate::trackarea::selection(&self.app), self.app.selected_track, self.app.armed);
                eprintln!("selected {:?} undo {:?}", self.app.selected_region, self.app.undo.iter().map(|u| u.0.clone()).collect::<Vec<_>>());
                eprintln!("cycle {:?} on {}", self.app.cycle, self.app.cycle_on());
                {
                    let e = self.app.engine.lock().unwrap_or_else(|e| e.into_inner());
                    eprintln!("transport playing {} pos {:.0} end {}", e.playing, e.pos, crate::projend::end(&self.app));
                }
                eprintln!("cells {:?}", self.app.live_loops.cells.iter().map(|(k, c)| (*k, c.name.clone(), c.length, c.looped, c.audio.is_some())).collect::<Vec<_>>());
            }
            // (the message shown, for the smoke check's "no placeholder" test)
            if let Some((m, _)) = &self.app.message {
                println!("LG_MESSAGE: {m}");
            }
            // (the check's own close after the snapshot: never the unsaved-changes question,
            // which would veto it and hang the run; quitask.rs)
            self.app.pf.quit_ok = true;
            let ctx2 = ctx.clone();
            let path = std::path::PathBuf::from(out);
            let cb = egui::ScreenshotCallback::new(move |img: std::sync::Arc<egui::ColorImage>| {
                let [w, h] = img.size;
                let bytes: Vec<u8> = img.pixels.iter().flat_map(|c| c.to_array()).collect();
                let _ = save_png(&path, w as u32, h as u32, &bytes);
                ctx2.send_viewport_cmd(egui::ViewportCommand::Close);
            });
            ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(cb));
        }
        ctx.request_repaint();
    }
}

fn p_notes(app: &app::App, t: usize, r: usize) -> Option<&[lg_core::events::Note]> {
    Some(&app.project.as_ref()?.tracks.get(t)?.regions.get(r)?.notes)
}

/// A minimal PNG writer (stored deflate blocks, no compression library needed).
fn save_png(path: &std::path::Path, w: u32, h: u32, rgba: &[u8]) -> std::io::Result<()> {
    fn crc(data: &[u8]) -> u32 {
        let mut c = 0xffff_ffffu32;
        for &b in data {
            c ^= b as u32;
            for _ in 0..8 {
                c = if c & 1 != 0 { 0xedb8_8320 ^ (c >> 1) } else { c >> 1 };
            }
        }
        !c
    }
    fn adler(data: &[u8]) -> u32 {
        let (mut a, mut b) = (1u32, 0u32);
        for &x in data {
            a = (a + x as u32) % 65521;
            b = (b + a) % 65521;
        }
        (b << 16) | a
    }
    let mut raw = Vec::with_capacity((w * 4 + 1) as usize * h as usize);
    for y in 0..h as usize {
        raw.push(0);
        raw.extend_from_slice(&rgba[y * w as usize * 4..(y + 1) * w as usize * 4]);
    }
    let mut z = vec![0x78, 0x01];
    let n_chunks = raw.chunks(65535).count();
    for (i, chunk) in raw.chunks(65535).enumerate() {
        z.push((i + 1 == n_chunks) as u8);
        let n = chunk.len() as u16;
        z.extend_from_slice(&n.to_le_bytes());
        z.extend_from_slice(&(!n).to_le_bytes());
        z.extend_from_slice(chunk);
    }
    z.extend_from_slice(&adler(&raw).to_be_bytes());
    let mut out = vec![0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a];
    let mut put = |tag: &[u8], data: &[u8]| {
        out.extend_from_slice(&(data.len() as u32).to_be_bytes());
        let mut c = tag.to_vec();
        c.extend_from_slice(data);
        out.extend_from_slice(&c);
        out.extend_from_slice(&crc(&c).to_be_bytes());
    };
    let mut ihdr = Vec::new();
    ihdr.extend_from_slice(&w.to_be_bytes());
    ihdr.extend_from_slice(&h.to_be_bytes());
    ihdr.extend_from_slice(&[8, 6, 0, 0, 0]);
    put(b"IHDR", &ihdr);
    put(b"IDAT", &z);
    put(b"IEND", &[]);
    std::fs::write(path, out)
}

#[cfg(test)]
mod tests {
    /// The running app is always inside Snap: its input step reaches the app's own, so Tab is
    /// kept from egui's focus there too (issue 5: before, only checks that called the app
    /// directly had it, and in the app Tab moved the focus under the Play Surface).
    #[test]
    fn the_wrapper_passes_input_to_the_app() {
        use eframe::App as _;
        let ctx = egui::Context::default();
        let mut snap = super::Snap::new(crate::tm::test_app());
        let tab = egui::Event::Key { key: egui::Key::Tab, physical_key: Some(egui::Key::Tab), pressed: true, repeat: false, modifiers: egui::Modifiers::NONE };
        let mut raw = egui::RawInput { events: vec![tab], ..Default::default() };
        snap.raw_input_hook(&ctx, &mut raw);
        assert!(raw.events.iter().all(|e| !matches!(e, egui::Event::Key { key: egui::Key::Tab, .. })), "Tab reached egui's focus step");
        assert_eq!(snap.app.held_tabs.len(), 1, "Tab kept for the key commands and the Play Surface");
    }
}
