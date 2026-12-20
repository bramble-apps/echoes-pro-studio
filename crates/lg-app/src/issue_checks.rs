//! Checks for the 0.1.10 bug reports (#20 bounce, #21 deleting MIDI regions, #22 the Pointer
//! Tool's note ends, #5 the Play Surface's keys), done the way a person does them: whole frames
//! as eframe runs them, the pointer pressed, moved in steps and let go, keys held down with
//! their repeats, clicks at a person's pace, and a bounce written to MP3 and M4A by ffmpeg and
//! compared with playback.

use crate::app::{App, Bottom};
use egui::{pos2, vec2, Event, Key, Modifiers, PointerButton, Pos2, Rect};

/// A frame as eframe runs it (raw_input_hook, then App::ui), a quarter second after the last
/// (so two clicks are never a double-click unless meant).
fn frame(app: &mut App, ctx: &egui::Context, events: Vec<Event>, pointer: Pos2) -> egui::FullOutput {
    use eframe::App as _;
    let t = ctx.data_mut(|d| {
        let t = d.get_temp_mut_or_default::<f64>(egui::Id::new("issue-checks-time"));
        *t += 0.25;
        *t
    });
    let mut input = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1600.0, 1000.0))), time: Some(t), ..Default::default() };
    input.events.push(Event::PointerMoved(pointer));
    input.events.extend(events);
    app.raw_input_hook(ctx, &mut input);
    let mut f = eframe::Frame::_new_kittest();
    ctx.run_ui(input, |ui| app.ui(ui, &mut f))
}

fn idle(app: &mut App, ctx: &egui::Context, at: Pos2, n: usize) {
    for _ in 0..n {
        std::mem::forget(frame(app, ctx, vec![], at));
    }
}

fn button(p: Pos2, pressed: bool) -> Event {
    Event::PointerButton { pos: p, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE }
}

fn click(app: &mut App, ctx: &egui::Context, p: Pos2) {
    std::mem::forget(frame(app, ctx, vec![button(p, true)], p));
    std::mem::forget(frame(app, ctx, vec![button(p, false)], p));
    idle(app, ctx, p, 1);
}

/// Presses at `from`, moves through `steps` (one frame each) and lets go at the last.
fn drag(app: &mut App, ctx: &egui::Context, from: Pos2, steps: &[Pos2]) {
    std::mem::forget(frame(app, ctx, vec![button(from, true)], from));
    for &p in steps {
        std::mem::forget(frame(app, ctx, vec![], p));
    }
    let last = *steps.last().unwrap_or(&from);
    std::mem::forget(frame(app, ctx, vec![button(last, false)], last));
    idle(app, ctx, last, 1);
}

fn key(k: Key, pressed: bool, repeat: bool) -> Event {
    Event::Key { key: k, physical_key: Some(k), pressed, repeat, modifiers: Modifiers::NONE }
}

/// A key tapped: down (with its character) and up.
fn tap(app: &mut App, ctx: &egui::Context, k: Key, ch: &str, at: Pos2) {
    std::mem::forget(frame(app, ctx, vec![key(k, true, false), Event::Text(ch.into())], at));
    std::mem::forget(frame(app, ctx, vec![key(k, false, false)], at));
}

fn regions(app: &App, t: usize) -> usize {
    app.project.as_ref().unwrap().tracks[t].regions.len()
}

/// Clicks along the Tracks area's lanes, as someone after a region does, until one of track
/// `t`'s regions is selected.
fn click_region_of(app: &mut App, ctx: &egui::Context, t: usize) -> Option<(usize, usize)> {
    let r = app.kf.tracks_rect?;
    let mut y = r.min.y + 30.0;
    while y < r.max.y - 4.0 {
        for f in [0.45, 0.6, 0.75] {
            let p = pos2(r.min.x + r.width() * f, y);
            click(app, ctx, p);
            if app.selected_regions.len() == 1 && app.selected_regions[0].0 == t {
                return Some(app.selected_regions[0]);
            }
        }
        y += 8.0;
    }
    None
}

/// A fresh app with the demo song, drawn a few times.
fn start(editor: bool) -> (App, egui::Context) {
    let ctx = egui::Context::default();
    let mut app = crate::tm::test_app();
    if editor {
        app.bottom = Bottom::PianoRoll;
    }
    idle(&mut app, &ctx, pos2(800.0, 500.0), 3);
    (app, ctx)
}

/// The demo song's keys track (an instrument track with a MIDI region).
const KEYS: usize = 2;

// ---- #21 -----------------------------------------------------------------------------------

/// Issue 21: a MIDI region clicked in the Tracks area goes with Backspace, Delete and Edit ▸
/// Delete, with the Piano Roll open below or not, and also after the Marquee tool was used (a
/// marquee left over took Delete before).
#[test]
fn delete_midi_regions_like_a_person() {
    for editor in [false, true] {
        for how in ["Backspace", "Delete", "menu"] {
            for marquee_first in [false, true] {
                let (mut app, ctx) = start(editor);
                if marquee_first {
                    // a marquee drawn with the Marquee tool somewhere else, then the Pointer back
                    app.ta.regions.marquee = Some(crate::regionops::Marquee { from: 3840 * 6, to: 3840 * 7, tracks: vec![0] });
                }
                let (t, _) = click_region_of(&mut app, &ctx, KEYS).expect("a click selected the keys region");
                assert!(crate::focus::tracks(&app));
                let before = regions(&app, t);
                let at = app.kf.tracks_rect.unwrap().center();
                match how {
                    "Backspace" => tap(&mut app, &ctx, Key::Backspace, "", at),
                    "Delete" => tap(&mut app, &ctx, Key::Delete, "", at),
                    _ => app.command(&ctx, "Delete"),
                }
                idle(&mut app, &ctx, at, 1);
                assert_eq!(regions(&app, t), before - 1, "{how} (Piano Roll open: {editor}, marquee before: {marquee_first}) deleted the MIDI region");
            }
        }
    }
}

// ---- #22 -----------------------------------------------------------------------------------

fn note_rects(ctx: &egui::Context) -> Vec<(usize, Rect)> {
    ctx.data(|d| d.get_temp::<Vec<(usize, Rect)>>(egui::Id::new("test-roll-note-rects"))).unwrap_or_default()
}

fn note(app: &App, k: usize) -> (u32, u32) {
    let (t, r) = app.selected_region.unwrap();
    let n = app.project.as_ref().unwrap().tracks[t].regions[r].notes[k];
    (n.pos, n.len)
}

/// Issue 22: with the Pointer Tool, a note grabbed at its end always gets longer, at its start
/// always moves its start (its end stays), in its middle always moves; however fast or slowly
/// the drag starts (egui reports a drag a few points after the press, which used to decide).
#[test]
fn pointer_tool_note_ends_like_a_person() {
    let (mut app, ctx) = start(true);
    app.select_regions(vec![(KEYS, 0)]);
    app.roll_tool = crate::edit::Tool::Pointer;
    // (scrolled to the region's start and zoomed in, as one would to work on a note)
    app.roll_scroll_x = 0.0;
    app.roll_bar_w = 300.0;
    app.roll_top = 72.0;
    idle(&mut app, &ctx, pos2(800.0, 800.0), 2);
    let ed = app.editor_rect;
    // the Piano Roll clicked (key focus), on its left where there are no notes
    let rects = note_rects(&ctx);
    assert!(!rects.is_empty(), "the Piano Roll shows the region's notes (scroll {} bar_w {} top {} editor {:?} region {:?})", app.roll_scroll_x, app.roll_bar_w, app.roll_top, ed, app.selected_region);
    let (k, r) = rects.iter().copied().filter(|(_, r)| r.width() >= 16.0 && r.min.x > ed.min.x + 90.0 && r.max.x < ed.max.x - 90.0).max_by(|a, b| a.1.width().total_cmp(&b.1.width())).unwrap_or_else(|| panic!("a wide note in view: editor {ed:?}, notes {:?}", rects.iter().take(8).collect::<Vec<_>>()));
    let y = r.center().y;
    let mut checked = 0;
    // each end dragged outward and inward (shorter: the case that moved the note before), the
    // middle both ways
    let cases = [("end", r.max.x - 2.0, 1.0f32), ("end", r.max.x - 2.0, -1.0), ("start", r.min.x + 2.0, -1.0), ("start", r.min.x + 2.0, 1.0), ("middle", r.center().x, 1.0), ("middle", r.center().x, -1.0)];
    let mut checked = 0;
    for first in [1.0, 2.0, 4.0, 6.0, 8.0, 12.0] {
        for (what, x0, dir) in cases {
            let before = note(&app, k);
            let p0 = pos2(x0, y);
            let steps: Vec<Pos2> = [first, first + 10.0, first + 24.0, first + 30.0].iter().map(|d| pos2(x0 + dir * d, y)).collect();
            drag(&mut app, &ctx, p0, &steps);
            let after = note(&app, k);
            let how = format!("grabbed at its {what}, dragged {} (first move {first} pt): {before:?} -> {after:?}", if dir > 0.0 { "right" } else { "left" });
            match what {
                "end" => {
                    assert_eq!(after.0, before.0, "{how}: the start stays");
                    assert!(if dir > 0.0 { after.1 > before.1 } else { after.1 < before.1 }, "{how}: the length changed");
                }
                "start" => {
                    assert_eq!(after.0 + after.1, before.0 + before.1, "{how}: the end stays");
                    assert!(if dir > 0.0 { after.0 > before.0 } else { after.0 < before.0 }, "{how}: the start moved");
                }
                _ => {
                    assert_eq!(after.1, before.1, "{how}: the length stays");
                    assert!(if dir > 0.0 { after.0 > before.0 } else { after.0 < before.0 }, "{how}: the note moved");
                }
            }
            app.undo();
            idle(&mut app, &ctx, steps[3], 1);
            assert_eq!(note(&app, k), before, "undo put it back");
            checked += 1;
        }
    }
    assert_eq!(checked, 36);
}

// ---- #5 ------------------------------------------------------------------------------------

/// Issue 5 on 0.1.10: Tab held down as the Play Surface's sustain pedal while playing (the
/// keyboard repeats it): the key focus never moves, no widget gets focus; Z and X go down and
/// back up an octave, again and again, and never zoom or show the Mixer. Musical Typing the same.
#[test]
fn play_surface_tab_held_and_z_x_like_a_person() {
    let (mut app, ctx) = start(false);
    app.selected_track = Some(KEYS);
    app.select_regions(vec![(KEYS, 0)]);
    crate::playsurface::command(&mut app, "Show Play Surface");
    let at = pos2(800.0, 500.0);
    idle(&mut app, &ctx, at, 3);
    let area = crate::focus::area(&app);
    let bottom = app.bottom;
    // Tab down, the chord played while it's held (A, D, G), the keyboard repeating Tab
    std::mem::forget(frame(&mut app, &ctx, vec![key(Key::Tab, true, false)], at));
    assert_eq!(crate::playsurface::sustain_down(&app), Some(true), "Tab pressed the sustain");
    for (i, (k, ch)) in [(Key::A, "a"), (Key::D, "d"), (Key::G, "g")].into_iter().enumerate() {
        std::mem::forget(frame(&mut app, &ctx, vec![key(k, true, false), Event::Text(ch.into()), key(Key::Tab, true, true)], at));
        for _ in 0..3 + i {
            std::mem::forget(frame(&mut app, &ctx, vec![key(Key::Tab, true, true)], at));
            assert_eq!(crate::focus::area(&app), area, "a held Tab's repeat moved the key focus");
            assert_eq!(ctx.memory(|m| m.focused()), None, "a held Tab's repeat gave a widget focus");
        }
        std::mem::forget(frame(&mut app, &ctx, vec![key(k, false, false)], at));
    }
    std::mem::forget(frame(&mut app, &ctx, vec![key(Key::Tab, false, false)], at));
    assert_eq!(crate::focus::area(&app), area);
    // Z, X: down an octave and back up, twice
    let oct = crate::playsurface::octave(&app).expect("the Play Surface is open");
    for _ in 0..2 {
        tap(&mut app, &ctx, Key::Z, "z", at);
        assert_eq!(crate::playsurface::octave(&app), Some(oct - 12), "Z: an octave down");
        tap(&mut app, &ctx, Key::X, "x", at);
        assert_eq!(crate::playsurface::octave(&app), Some(oct), "X: back up an octave");
    }
    tap(&mut app, &ctx, Key::X, "x", at);
    assert_eq!(crate::playsurface::octave(&app), Some(oct + 12), "X: up again");
    tap(&mut app, &ctx, Key::Z, "z", at);
    assert_eq!(app.bottom, bottom, "X didn't show or hide the Mixer");
    // held Z (repeats): still the Play Surface's
    std::mem::forget(frame(&mut app, &ctx, vec![key(Key::Z, true, false)], at));
    for _ in 0..4 {
        std::mem::forget(frame(&mut app, &ctx, vec![key(Key::Z, true, true)], at));
    }
    std::mem::forget(frame(&mut app, &ctx, vec![key(Key::Z, false, false)], at));
    assert_eq!(crate::playsurface::octave(&app), Some(oct - 12), "a held Z went down once");
    assert_eq!(crate::focus::area(&app), area);
    // Musical Typing instead: a held Tab is its sustain, the focus stays
    crate::playsurface::command(&mut app, "Show Play Surface");
    app.key_command(&ctx, "Show/Hide Musical Typing");
    idle(&mut app, &ctx, at, 2);
    assert!(app.live.typing_open, "Musical Typing is open");
    std::mem::forget(frame(&mut app, &ctx, vec![key(Key::Tab, true, false)], at));
    for _ in 0..5 {
        std::mem::forget(frame(&mut app, &ctx, vec![key(Key::Tab, true, true)], at));
        assert_eq!(crate::focus::area(&app), area, "a held Tab's repeat in Musical Typing moved the key focus");
    }
    std::mem::forget(frame(&mut app, &ctx, vec![key(Key::Tab, false, false)], at));
}

// ---- #20 -----------------------------------------------------------------------------------

/// Playback: the app's own engine rendered from `from` to `to`, as the device callback runs it.
fn playback(app: &App, from: u32, to: u32) -> Vec<f32> {
    let mut e = app.engine.lock().unwrap_or_else(|e| e.into_inner());
    e.all_off();
    e.cycle_on = false;
    e.end = None;
    e.pos = from as f64;
    e.playing = true;
    let mut out = Vec::new();
    let mut buf = vec![0f32; 2 * 256];
    while e.pos < to as f64 {
        crate::share::render_block(&mut e, &mut buf);
        out.extend_from_slice(&buf);
    }
    e.playing = false;
    e.all_off();
    out
}

fn mono(x: &[f32]) -> Vec<f32> {
    x.chunks(2).map(|c| (c[0] + c.get(1).copied().unwrap_or(0.0)) * 0.5).collect()
}

fn rms(x: &[f32]) -> f32 {
    (x.iter().map(|v| v * v).sum::<f32>() / x.len().max(1) as f32).sqrt()
}

/// The best normalised correlation of `b` against `a` within ±`lag` frames, over `a`'s
/// [from, to) frames.
fn best_corr(a: &[f32], b: &[f32], from: usize, to: usize, lag: isize) -> f32 {
    let mut best = -1.0f32;
    let mut l = -lag;
    while l <= lag {
        let (mut ab, mut aa, mut bb) = (0.0f64, 0.0f64, 0.0f64);
        for i in from..to {
            let j = i as isize + l;
            if j < 0 || j as usize >= b.len() || i >= a.len() {
                continue;
            }
            let (x, y) = (a[i] as f64, b[j as usize] as f64);
            ab += x * y;
            aa += x * x;
            bb += y * y;
        }
        let c = (ab / (aa.sqrt() * bb.sqrt()).max(1e-12)) as f32;
        best = best.max(c);
        l += 1;
    }
    best
}

fn decode(path: &std::path::Path, rate: u32) -> Vec<f32> {
    let out = std::process::Command::new("ffmpeg").args(["-hide_banner", "-loglevel", "error", "-i"]).arg(path).args(["-f", "f32le", "-ac", "2", "-ar", &rate.to_string(), "-"]).output().expect("ffmpeg runs");
    assert!(out.status.success(), "ffmpeg decoded {}", path.display());
    out.stdout.chunks_exact(4).map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]])).collect()
}

/// Issue 20: File ▸ Bounce to MP3 and M4A sounds as playback does: the song with a sustain
/// pedal held on the keys (a region controller) bounced, decoded again and compared with the
/// app's own playback of the same bars: the same sound (correlation) at the same level.
#[test]
fn bounce_mp3_m4a_sounds_like_playback() {
    if std::process::Command::new("ffmpeg").arg("-version").output().is_err() {
        eprintln!("no ffmpeg: skipped");
        return;
    }
    let (mut app, ctx) = start(false);
    {
        let p = app.project.as_mut().unwrap();
        let rg = &mut p.tracks[KEYS].regions[0];
        rg.ext.events.push(lg_core::events::Control { kind: 0xB0, channel: 0, pos: 0, number: 64, value: 127 });
    }
    app.after_edit();
    app.load_engine();
    idle(&mut app, &ctx, pos2(800.0, 500.0), 3);
    let (from, to) = (0u32, 4 * 3840);
    let rate = crate::audio::rate();
    let live = playback(&app, from, to);
    assert!(rms(&live) > 1e-3, "playback makes sound");
    let dir = std::env::temp_dir().join(format!("lg-issue20-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let o = crate::share::Opts { start: from, end: to, mp3: true, m4a: true, pcm: false, tail: false, second_pass: false, normalize: lg_core::trackmix::Normalize::Off, mode: crate::share::Mode::Offline, ..Default::default() };
    let files = crate::share::bounce_now(&app, &o, dir.join("Bounce")).expect("bounced");
    assert_eq!(files.len(), 2, "an MP3 and an M4A");
    let lm = mono(&live);
    let (a, b) = (rate as usize / 2, rate as usize * 4);
    for f in &files {
        let got = decode(f, rate);
        let gm = mono(&got);
        let c = best_corr(&lm, &gm, a, b.min(lm.len()), 3000);
        let db = 20.0 * (rms(&gm[a..b.min(gm.len())]) / rms(&lm[a..b.min(lm.len())])).log10();
        eprintln!("{}: correlation {c:.3}, level {db:+.2} dB", f.display());
        assert!(c > 0.9, "{} sounds like playback (correlation {c:.3})", f.display());
        assert!(db.abs() < 1.0, "{} is as loud as playback ({db:+.2} dB)", f.display());
    }
    // the bounce engine as before the fix (no region controllers): different
    let mut old = crate::surround_ui::offline(&app).unwrap();
    old.fx.controls.clear();
    let (l, r) = crate::share::render(old, from, to, false, false, false, None).unwrap();
    let old_mix: Vec<f32> = l.iter().zip(r.iter()).flat_map(|(x, y)| [*x, *y]).collect();
    let om = mono(&old_mix);
    let fixed = crate::share::render(crate::surround_ui::offline(&app).unwrap(), from, to, false, false, false, None).unwrap();
    let fm: Vec<f32> = fixed.0.iter().zip(fixed.1.iter()).map(|(x, y)| (x + y) * 0.5).collect();
    let c_old = best_corr(&lm, &om, a, b.min(lm.len()), 0);
    let c_new = best_corr(&lm, &fm, a, b.min(lm.len()), 0);
    eprintln!("bounce engine vs playback: before the fix {c_old:.3}, now {c_new:.3}");
    assert!(c_new > 0.97, "the bounce engine renders what playback does ({c_new:.3})");
    let _ = std::fs::remove_dir_all(&dir);
}

/// The bounce engine as 0.1.10 made it (the tracks, auxes, routing, master and automation only).
fn old_offline(app: &App) -> crate::audio::Engine {
    let src = app.engine.lock().unwrap_or_else(|e| e.into_inner());
    let mut e = crate::audio::Engine::new();
    e.tempo = src.tempo;
    e.tempo_map = src.tempo_map.clone();
    e.tracks = src.tracks.clone();
    e.auxes = src.auxes.clone();
    e.track_out = src.track_out.clone();
    e.track_bypass = src.track_bypass.clone();
    e.master_inserts = src.master_inserts.clone();
    e.master_bypass = src.master_bypass.clone();
    e.compensate = src.compensate;
    e.param_auto = src.param_auto.clone();
    e.timeline = src.timeline.clone();
    e.master = src.master;
    let sf = src.soundfont.clone();
    drop(src);
    e.load_soundfont(sf.as_deref());
    crate::surround::to_engine(app, &mut e);
    e
}

/// Issue 20 on real Logic projects (LG_ISSUE20_PROJECTS: paths separated by ':'): each opened,
/// its playback rendered and compared with the bounce engine before and after the fix.
#[test]
fn bounce_real_projects_like_playback() {
    let Ok(list) = std::env::var("LG_ISSUE20_PROJECTS") else { return };
    for path in list.split(':').filter(|p| !p.is_empty()) {
        let (mut app, ctx) = start(false);
        app.open_path(std::path::Path::new(path));
        idle(&mut app, &ctx, pos2(800.0, 500.0), 4);
        app.load_engine();
        idle(&mut app, &ctx, pos2(800.0, 500.0), 4);
        let end = app.project.as_ref().map_or(0, |p| p.tracks.iter().flat_map(|t| t.regions.iter()).map(|r| r.start + r.length).max().unwrap_or(0)).clamp(3840, 8 * 3840);
        let live = mono(&playback(&app, 0, end));
        let to_mono = |(l, r): (Vec<f32>, Vec<f32>)| -> Vec<f32> { l.iter().zip(r.iter()).map(|(x, y)| (x + y) * 0.5).collect() };
        let old = to_mono(crate::share::render(old_offline(&app), 0, end, false, false, false, None).unwrap());
        let new = to_mono(crate::share::render(crate::surround_ui::offline(&app).unwrap(), 0, end, false, false, false, None).unwrap());
        let n = live.len().min(old.len()).min(new.len());
        let lvl = |x: &[f32]| 20.0 * (rms(&x[..n]) / rms(&live[..n]).max(1e-9)).log10();
        let peak = |x: &[f32]| x[..n].iter().fold(0.0f32, |m, v| m.max(v.abs()));
        eprintln!(
            "{}: playback rms {:.4} peak {:.2} | 0.1.10 bounce corr {:.3} level {:+.2} dB peak {:.2} | fixed corr {:.3} level {:+.2} dB peak {:.2}",
            std::path::Path::new(path).file_name().unwrap().to_string_lossy(),
            rms(&live[..n]),
            peak(&live),
            best_corr(&live, &old, 0, n, 0),
            lvl(&old),
            peak(&old),
            best_corr(&live, &new, 0, n, 0),
            lvl(&new),
            peak(&new)
        );
    }
}

/// Issue 20 without a General MIDI SoundFont on the system (none installed: most desktops): the
/// bounce engine builds the tracks' instruments all the same, so the keys play their instrument
/// and not the fallback beep, and the bounce sounds as playback.
#[test]
fn bounce_without_a_soundfont_plays_the_instruments() {
    let (app, _ctx) = start(false);
    let (from, to) = (0u32, 2 * 3840);
    let live = mono(&playback(&app, from, to));
    let mut e = crate::surround_ui::offline(&app).unwrap();
    // (as a system with no SoundFont makes it: nothing built yet, then no SoundFont read)
    e.units.clear();
    e.synths.clear();
    e.set_soundfont(Ok(None));
    assert!(e.units.get(KEYS).is_some_and(|u| u.instrument.is_some()), "the keys' instrument is built");
    let (l, r) = crate::share::render(e, from, to, false, false, false, None).unwrap();
    let m: Vec<f32> = l.iter().zip(r.iter()).map(|(x, y)| (x + y) * 0.5).collect();
    let n = live.len().min(m.len());
    let c = best_corr(&live, &m, 0, n, 0);
    eprintln!("no SoundFont: bounce vs playback correlation {c:.3}");
    assert!(c > 0.9, "the bounce sounds as playback ({c:.3})");
}
