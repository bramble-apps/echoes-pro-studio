//! SysEx and Meta events in MIDI regions and the Event List.
//!
//! SysEx: a region keeps whole messages (F0 ... F7) at ticks from its start (`RegionExt::sysex`).
//! The Event List shows one row: Status holds the data bytes between a circled S (F0) and a
//! circled E (F7), decimal, or hexadecimal with View ▸ SysEx in Hex Format; with Additional
//! Info on, Length/Info shows the message as ASCII. Clicking Status or Length/Info opens a
//! text field, Return confirms. The Channel column is unused.
//!
//! Meta events: `Control`s of kind 0xFF in `RegionExt::events` (Ch 1-16, Num = function, Val =
//! value, Length/Info = the function's name). 47 sends one byte (0-255) to the track's MIDI
//! out, 49 switches to the screenset in Val, 50 (Project Select, the default when inserting
//! one) sends a MIDI Song Select to a data filer / player, 122 / 123 are MapSet's value /
//! position pair (named only).
//!
//! Playback: `play` (called each frame from tm::external_midi) sends what the playhead passed.
//! Recording: SysEx messages arriving while recording are kept (`record_in`) and put into the
//! region the take made (`attach_recorded`). Saved in Studio's region-params sidecar.

use std::sync::Mutex;

use egui::{Align2, Color32, Rect, Sense};
use lg_core::events::Control;
use lg_core::project::Region;
use lg_core::sysexfader::byte_text;

use crate::app::App;

pub const COMMANDS: &[&str] = &["SysEx in Hex Format"];

/// `Control::kind` of a meta event.
pub const META: u8 = 0xFF;
pub const SEND_BYTE: u8 = 47;
pub const SCREENSET: u8 = 49;
pub const PROJECT_SELECT: u8 = 50;
pub const MAPSET_VALUE: u8 = 122;
pub const MAPSET_POSITION: u8 = 123;

pub const CIRCLED_S: &str = "Ⓢ";
pub const CIRCLED_E: &str = "Ⓔ";

pub fn is_meta(c: &Control) -> bool {
    c.kind == META
}

/// A new meta event at `pos` (ticks from the region's start): Project Select, channel 1.
pub fn new_meta(pos: u32) -> Control {
    Control { kind: META, channel: 0, pos, number: PROJECT_SELECT, value: 0 }
}

/// A new SysEx message at the playhead: Logic's empty one (just F0 F7).
pub fn new_sysex() -> Vec<u8> {
    vec![0xF0, 0xF7]
}

/// The function's name (Length/Info of a meta event).
pub fn meta_name(num: u8) -> String {
    match num {
        SEND_BYTE => "Send Byte to MIDI".into(),
        SCREENSET => "Screenset".into(),
        PROJECT_SELECT => "Project Select".into(),
        MAPSET_VALUE => "MapSet Value".into(),
        MAPSET_POSITION => "MapSet Position".into(),
        n => format!("Meta Event {n}"),
    }
}

/// Length/Info of a meta event: the name, or "Send Byte $hex" for 47.
pub fn meta_info(c: &Control) -> String {
    if c.number == SEND_BYTE {
        format!("Send Byte ${:02X}", c.value)
    } else {
        meta_name(c.number)
    }
}

/// The data of a message: without the F0 and F7 ends.
pub fn data(bytes: &[u8]) -> &[u8] {
    let b = bytes.strip_prefix(&[0xF0]).unwrap_or(bytes);
    b.strip_suffix(&[0xF7]).unwrap_or(b)
}

/// The whole message of some data bytes.
pub fn wrap(d: &[u8]) -> Vec<u8> {
    let mut v = vec![0xF0];
    v.extend_from_slice(d);
    v.push(0xF7);
    v
}

/// The Status column: ⓢ the data bytes ⓔ, decimal or (hex) `$41`.
pub fn status_text(bytes: &[u8], hex: bool) -> String {
    let mut out = vec![CIRCLED_S.to_string()];
    out.extend(data(bytes).iter().map(|b| byte_text(*b, hex)));
    out.push(CIRCLED_E.to_string());
    out.join(" ")
}

/// What the Status text field starts with (the bytes only; the ends are implied).
pub fn status_edit_text(bytes: &[u8], hex: bool) -> String {
    data(bytes).iter().map(|b| byte_text(*b, hex)).collect::<Vec<_>>().join(" ")
}

/// Length/Info with Additional Info on: the data as ASCII (other bytes as dots).
pub fn ascii_text(bytes: &[u8]) -> String {
    data(bytes).iter().map(|&b| if (0x20..0x7F).contains(&b) { b as char } else { '.' }).collect()
}

/// A typed Status: bytes in decimal or `$hex` (bare hex too when the list is in hex format);
/// the circled S / E, F0 and F7 are accepted and dropped. None when a byte isn't 0-127.
pub fn parse_status(text: &str, hex: bool) -> Option<Vec<u8>> {
    let mut d = Vec::new();
    for w in text.split_whitespace() {
        if w == CIRCLED_S || w == CIRCLED_E {
            continue;
        }
        let up = w.to_ascii_uppercase();
        if d.is_empty() && (up == "$F0" || up == "240") {
            continue;
        }
        if up == "$F7" || up == "247" {
            continue;
        }
        let v = if let Some(h) = w.strip_prefix('$') {
            u32::from_str_radix(h, 16).ok()?
        } else if hex && w.chars().all(|c| c.is_ascii_hexdigit()) {
            u32::from_str_radix(w, 16).ok()?
        } else {
            w.parse::<u32>().ok()?
        };
        if v > 127 {
            return None;
        }
        d.push(v as u8);
    }
    Some(wrap(&d))
}

/// A typed ASCII message: every character becomes its byte (7-bit only).
pub fn parse_ascii(text: &str) -> Option<Vec<u8>> {
    text.chars().all(|c| c.is_ascii()).then(|| wrap(text.as_bytes()))
}

// ---------------------------------------------------------------- playback

/// What a passing event does.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Out {
    /// bytes to the track's MIDI out
    Bytes(Vec<u8>),
    Screenset(u8),
}

/// The SysEx and meta events of the MIDI regions of every track with a position in
/// [from, to) ticks: (track, what), in order.
pub fn due(tracks: &[lg_core::Track], from: f64, to: f64) -> Vec<(usize, Out)> {
    let mut v: Vec<(f64, usize, Out)> = Vec::new();
    for (t, tr) in tracks.iter().enumerate() {
        for r in tr.regions.iter().filter(|r| !r.muted && r.audio.is_none()) {
            let hit = |pos: u32| {
                let at = (r.start + pos) as f64;
                pos < r.length && at >= from && at < to
            };
            for (pos, b) in r.ext.sysex.iter().filter(|e| hit(e.0)) {
                v.push(((r.start + pos) as f64, t, Out::Bytes(b.clone())));
            }
            for c in r.ext.events.iter().filter(|c| is_meta(c) && hit(c.pos)) {
                let o = match c.number {
                    SEND_BYTE => Out::Bytes(vec![c.value]),
                    SCREENSET => Out::Screenset(c.value),
                    PROJECT_SELECT => Out::Bytes(vec![0xF3, c.value & 0x7F]),
                    _ => continue,
                };
                v.push(((r.start + c.pos) as f64, t, o));
            }
        }
    }
    v.sort_by(|a, b| a.0.total_cmp(&b.0));
    v.into_iter().map(|(_, t, o)| (t, o)).collect()
}

/// Each frame while playing: what the playhead passed since the last frame goes out (a jump of
/// more than two beats sends nothing: a locate isn't playback).
pub fn play(app: &mut App, from: f64, to: f64) {
    if to <= from || to - from > (lg_core::events::PPQ * 2) as f64 {
        return;
    }
    let Some(p) = app.project.as_ref() else { return };
    let outs = due(&p.tracks, from, to);
    if outs.is_empty() {
        return;
    }
    let port = |t: usize| p.tracks.get(t).and_then(|x| x.extra.set.external.as_ref()).map(|e| e.port.clone()).unwrap_or_default();
    let jobs: Vec<(String, Out)> = outs.into_iter().filter(|(t, _)| p.tracks.get(*t).is_some_and(|x| !x.mute && !x.extra.set.off)).map(|(t, o)| (port(t), o)).collect();
    for (port, o) in jobs {
        match o {
            Out::Bytes(b) => crate::trackops::midi_send(app, &port, &b),
            Out::Screenset(n) => crate::screensets::go_slot(app, n as u32),
        }
    }
}

// ---------------------------------------------------------------- recording

static PENDING: Mutex<Vec<(f64, Vec<u8>)>> = Mutex::new(Vec::new());

/// A SysEx message from MIDI input while recording is kept for the take. Returns whether it
/// was taken.
pub fn record_in(app: &App, bytes: &[u8]) -> bool {
    if bytes.len() < 2 || bytes[0] != 0xF0 || bytes[bytes.len() - 1] != 0xF7 || !app.recording() || crate::recording::midi_target(app).is_none() {
        return false;
    }
    if let Ok(mut g) = PENDING.lock() {
        g.push((app.position(), bytes.to_vec()));
    }
    true
}

pub fn has_pending() -> bool {
    PENDING.lock().is_ok_and(|g| !g.is_empty())
}

pub fn clear_pending() {
    if let Ok(mut g) = PENDING.lock() {
        g.clear();
    }
}

fn take_pending() -> Vec<(f64, Vec<u8>)> {
    PENDING.lock().map(|mut g| std::mem::take(&mut *g)).unwrap_or_default()
}

/// Puts `msgs` (absolute tick, message) into the regions of track `t` they fall in; where there
/// is none, a one-bar region is made for them. Returns whether anything was put.
pub fn put_into(tracks: &mut [lg_core::Track], t: usize, msgs: Vec<(f64, Vec<u8>)>, bar: u32) -> bool {
    let Some(tr) = tracks.get_mut(t) else { return false };
    let mut any = false;
    for (at, b) in msgs {
        let at = at.max(0.0) as u32;
        let k = tr.regions.iter().rposition(|r| r.audio.is_none() && at >= r.start && at < r.start + r.length.max(1));
        let k = match k {
            Some(k) => k,
            None => {
                let start = at / bar.max(1) * bar.max(1);
                tr.regions.push(Region { name: tr.name.clone(), start, length: bar.max(1), notes: Vec::new(), audio: None, muted: false, source: None, origin: None, props: Default::default(), ext: Default::default() });
                tr.regions.len() - 1
            }
        };
        let r = &mut tr.regions[k];
        let pos = at - r.start;
        r.ext.sysex.push((pos, b));
        r.ext.sysex.sort_by_key(|e| e.0);
        any = true;
    }
    any
}

/// When a take is placed on track `t`: the SysEx kept while recording goes into its region.
pub fn attach_recorded(app: &mut App, t: usize) -> bool {
    let msgs = take_pending();
    if msgs.is_empty() {
        return false;
    }
    let bar = app.bar_ticks();
    let done = app.project.as_mut().is_some_and(|p| put_into(&mut p.tracks, t, msgs, bar));
    if done {
        app.after_edit();
    }
    done
}

// ---------------------------------------------------------------- the Event List's cells

#[derive(Clone, Default)]
struct Editing {
    row: usize,
    ascii: bool,
    text: String,
}

fn edit_id() -> egui::Id {
    egui::Id::new("lg-evsysex-edit")
}

/// What a SysEx row's cells did this frame.
#[derive(Default)]
pub struct CellOut {
    /// the message after a confirmed edit
    pub edited: Option<Vec<u8>>,
    pub clicked: bool,
}

/// Draws SysEx row `idx`: the Status text over `status` (the Ch / Num / Val columns are
/// unused) and Length/Info in `info`; clicking either opens a text field, Return confirms,
/// Escape cancels.
#[allow(clippy::too_many_arguments)]
pub fn cells(ui: &mut egui::Ui, idx: usize, bytes: &[u8], status: Rect, info: Rect, hex: bool, additional: bool, txt: Color32) -> CellOut {
    let mut out = CellOut::default();
    let ctx = ui.ctx().clone();
    let cur: Option<Editing> = ctx.data(|d| d.get_temp(edit_id())).filter(|e: &Editing| e.row == idx);
    let f = crate::look::regular(12.0);
    let p = ui.painter().clone();
    // (the Status cell reaches over the Ch, Num and Val columns)
    for (which_ascii, r) in [(false, status), (true, info)] {
        let editing = cur.as_ref().is_some_and(|e| e.ascii == which_ascii);
        if editing {
            let mut e = cur.clone().unwrap_or_default();
            let id = ui.id().with(("evsx-text", idx, which_ascii));
            let mut c = ui.new_child(egui::UiBuilder::new().max_rect(r));
            let resp = c.add(egui::TextEdit::singleline(&mut e.text).id(id).desired_width(r.width()).font(f.clone()));
            if !resp.has_focus() && !resp.lost_focus() {
                resp.request_focus();
            }
            let enter = resp.lost_focus() && ctx.input(|i| i.key_pressed(egui::Key::Enter));
            let esc = ctx.input(|i| i.key_pressed(egui::Key::Escape));
            if enter {
                let parsed = if e.ascii { parse_ascii(&e.text) } else { parse_status(&e.text, hex) };
                out.edited = parsed;
                ctx.data_mut(|d| d.remove::<Editing>(edit_id()));
            } else if esc || resp.lost_focus() {
                ctx.data_mut(|d| d.remove::<Editing>(edit_id()));
            } else {
                ctx.data_mut(|d| d.insert_temp(edit_id(), e));
            }
            continue;
        }
        let shown = if which_ascii {
            if additional { ascii_text(bytes) } else { format!("{} bytes", data(bytes).len()) }
        } else {
            status_text(bytes, hex)
        };
        p.with_clip_rect(r).text(egui::pos2(r.min.x + 2.0, r.center().y), Align2::LEFT_CENTER, shown, f.clone(), txt);
        let resp = ui.interact(r, ui.id().with(("evsx-cell", idx, which_ascii)), Sense::click());
        if resp.clicked() {
            out.clicked = true;
            let text = if which_ascii && additional { ascii_text(bytes) } else { status_edit_text(bytes, hex) };
            ctx.data_mut(|d| d.insert_temp(edit_id(), Editing { row: idx, ascii: which_ascii && additional, text }));
        }
    }
    out
}

/// Whether a text field is open on any SysEx row (key commands wait).
pub fn editing(ctx: &egui::Context) -> bool {
    ctx.data(|d| d.get_temp::<Editing>(edit_id())).is_some()
}

// ---------------------------------------------------------------- saved with the project

fn hexs(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

fn unhex(s: &str) -> Vec<u8> {
    (0..s.len() / 2).filter_map(|i| u8::from_str_radix(&s[i * 2..i * 2 + 2], 16).ok()).collect()
}

/// One line per SysEx message (`sysex`: track, region index, region start, position, bytes in
/// hex) and per meta event (`meta`: track, region index, region start, position, channel,
/// number, value).
pub fn extras_text(p: &lg_core::Project) -> String {
    let mut out = String::new();
    for (t, tr) in p.tracks.iter().enumerate() {
        for (r, x) in tr.regions.iter().enumerate() {
            for (pos, b) in &x.ext.sysex {
                out += &format!("sysex\t{t}\t{r}\t{}\t{pos}\t{}\n", x.start, hexs(b));
            }
            for c in x.ext.events.iter().filter(|c| is_meta(c)) {
                out += &format!("meta\t{t}\t{r}\t{}\t{}\t{}\t{}\t{}\n", x.start, c.pos, c.channel, c.number, c.value);
            }
        }
    }
    out
}

pub fn apply_extras(p: &mut lg_core::Project, text: &str) -> bool {
    let mut any = false;
    for l in text.lines() {
        let w: Vec<&str> = l.split('\t').collect();
        let region = |p: &mut lg_core::Project| -> Option<usize> {
            let (t, r, s) = (w.get(1)?.parse::<usize>().ok()?, w.get(2)?.parse::<usize>().ok()?, w.get(3)?.parse::<u32>().ok()?);
            p.tracks.get(t)?.regions.get(r).filter(|x| x.start == s).map(|_| t * 1_000_000 + r)
        };
        match w.first().copied() {
            Some("sysex") if w.len() >= 6 => {
                let (Some(k), Ok(pos)) = (region(p), w[4].parse::<u32>()) else { continue };
                p.tracks[k / 1_000_000].regions[k % 1_000_000].ext.sysex.push((pos, unhex(w[5])));
                any = true;
            }
            Some("meta") if w.len() >= 8 => {
                let (Some(k), Ok(pos), Ok(channel), Ok(number), Ok(value)) = (region(p), w[4].parse::<u32>(), w[5].parse::<u8>(), w[6].parse::<u8>(), w[7].parse::<u8>()) else { continue };
                p.tracks[k / 1_000_000].regions[k % 1_000_000].ext.events.push(Control { kind: META, channel, pos, number, value });
                any = true;
            }
            _ => {}
        }
    }
    if any {
        for r in p.tracks.iter_mut().flat_map(|t| t.regions.iter_mut()) {
            r.ext.events.sort_by_key(|e| e.pos);
            r.ext.sysex.sort_by_key(|e| e.0);
        }
    }
    any
}

#[cfg(test)]
mod tests {
    use super::*;
    use lg_core::{Track, TrackKind};


    fn region(start: u32, length: u32) -> Region {
        Region { name: "r".into(), start, length, notes: Vec::new(), audio: None, muted: false, source: None, origin: None, props: Default::default(), ext: Default::default() }
    }

    fn track() -> Track {
        let mut t = Track::new("Synth", TrackKind::Instrument);
        t.regions.push(region(0, 3840));
        t
    }

    #[test]
    fn status_shows_circled_ends_and_decimal_or_hex() {
        let m = [0xF0, 0x41, 0x10, 0x7F, 0xF7];
        assert_eq!(status_text(&m, false), "Ⓢ 65 16 127 Ⓔ");
        assert_eq!(status_text(&m, true), "Ⓢ $41 $10 $7F Ⓔ");
        assert_eq!(status_text(&[0xF0, 0xF7], false), "Ⓢ Ⓔ");
        assert!(COMMANDS.contains(&"SysEx in Hex Format"));
    }

    #[test]
    fn additional_info_is_ascii() {
        let m = wrap(b"Hi!\x01");
        assert_eq!(ascii_text(&m), "Hi!.");
    }

    #[test]
    fn typed_text_makes_the_message() {
        assert_eq!(parse_status("65 16 $7F", false), Some(vec![0xF0, 65, 16, 0x7F, 0xF7]));
        assert_eq!(parse_status("Ⓢ 41 10 Ⓔ", true), Some(vec![0xF0, 0x41, 0x10, 0xF7]));
        assert_eq!(parse_status("41 10", false), Some(vec![0xF0, 41, 10, 0xF7]));
        assert_eq!(parse_status("128", false), None);
        assert_eq!(parse_ascii("Hello"), Some(wrap(b"Hello")));
        assert_eq!(parse_ascii("é"), None);
        // the circled bytes round-trip through the text field
        let m = vec![0xF0, 1, 2, 3, 0xF7];
        assert_eq!(parse_status(&status_edit_text(&m, true), true), Some(m.clone()));
        assert_eq!(parse_status(&status_edit_text(&m, false), false), Some(m));
    }

    #[test]
    fn meta_defaults_names_and_send_byte() {
        let m = new_meta(100);
        assert_eq!((m.number, m.channel, meta_info(&m)), (50, 0, "Project Select".to_string()));
        assert_eq!(meta_info(&Control { number: 47, value: 255, ..m }), "Send Byte $FF");
        assert_eq!(meta_info(&Control { number: 47, value: 7, ..m }), "Send Byte $07");
        assert_eq!(meta_name(49), "Screenset");
        assert_eq!(meta_name(123), "MapSet Position");
        assert_eq!(meta_name(122), "MapSet Value");
    }

    #[test]
    fn playback_sends_sysex_bytes_and_screensets_in_the_window() {
        let mut t = track();
        t.regions[0].ext.sysex.push((100, wrap(&[1, 2])));
        t.regions[0].ext.events.push(Control { kind: META, channel: 0, pos: 200, number: SEND_BYTE, value: 250 });
        t.regions[0].ext.events.push(Control { kind: META, channel: 0, pos: 300, number: SCREENSET, value: 3 });
        t.regions[0].ext.events.push(Control { kind: META, channel: 0, pos: 400, number: PROJECT_SELECT, value: 9 });
        let tr = [t];
        assert_eq!(due(&tr, 0.0, 100.0), vec![]);
        assert_eq!(due(&tr, 0.0, 101.0), vec![(0, Out::Bytes(vec![0xF0, 1, 2, 0xF7]))]);
        assert_eq!(due(&tr, 101.0, 1000.0), vec![(0, Out::Bytes(vec![250])), (0, Out::Screenset(3)), (0, Out::Bytes(vec![0xF3, 9]))]);
        // a muted region plays nothing
        let mut m = tr.clone();
        m[0].regions[0].muted = true;
        assert!(due(&m, 0.0, 1000.0).is_empty());
    }

    #[test]
    fn recorded_sysex_lands_in_the_region_or_makes_one() {
        let mut tr = vec![track()];
        assert!(put_into(&mut tr, 0, vec![(500.0, wrap(&[9]))], 3840));
        assert_eq!(tr[0].regions[0].ext.sysex, vec![(500, wrap(&[9]))]);
        assert!(put_into(&mut tr, 0, vec![(4000.0, wrap(&[8]))], 3840));
        assert_eq!(tr[0].regions.len(), 2);
        assert_eq!((tr[0].regions[1].start, tr[0].regions[1].ext.sysex[0].0), (3840, 160));
    }

    #[test]
    fn sysex_moves_with_copies_splits_and_saves() {
        let mut p = lg_core::Project::default();
        let mut t = track();
        t.regions[0].ext.sysex.push((100, wrap(&[1])));
        t.regions[0].ext.sysex.push((2000, wrap(&[2, 3])));
        t.regions[0].ext.events.push(Control { kind: META, channel: 4, pos: 2100, number: 47, value: 200 });
        p.tracks.push(t);
        // a copy keeps them (they are relative to the region)
        let mut copy = p.tracks[0].regions[0].clone();
        lg_core::regions::shift(&mut copy, 960);
        assert_eq!(copy.ext.sysex, p.tracks[0].regions[0].ext.sysex);
        // a split divides them, the second part counts from its own start
        let (mut a, mut b) = (p.tracks[0].regions[0].ext.clone(), p.tracks[0].regions[0].ext.clone());
        lg_core::regions::split_events(&mut a, &mut b, 1920);
        assert_eq!(a.sysex, vec![(100, wrap(&[1]))]);
        assert_eq!(b.sysex, vec![(80, wrap(&[2, 3]))]);
        assert_eq!(b.events[0].pos, 180);
        // saved and loaded
        let text = extras_text(&p);
        let mut q = lg_core::Project::default();
        q.tracks.push(track());
        assert!(apply_extras(&mut q, &text));
        assert_eq!(q.tracks[0].regions[0].ext.sysex, p.tracks[0].regions[0].ext.sysex);
        assert_eq!(q.tracks[0].regions[0].ext.events, p.tracks[0].regions[0].ext.events);
    }

    #[test]
    fn play_sends_to_the_external_port_and_switches_screensets() {
        let ctx = egui::Context::default();
        let mut a = App::new(&eframe::CreationContext::_new_kittest(ctx), None);
        a.set_project(crate::demo::song(), true);
        let p = a.project.as_mut().unwrap();
        let mut t = track();
        t.extra.set.external = Some(lg_core::trackmix::External { port: "No Such Port".into(), channel: 1, ..Default::default() });
        t.regions[0].ext.sysex.push((100, wrap(&[7])));
        t.regions[0].ext.events.push(Control { kind: META, channel: 0, pos: 200, number: SEND_BYTE, value: 200 });
        t.regions[0].ext.events.push(Control { kind: META, channel: 0, pos: 300, number: SCREENSET, value: 4 });
        p.tracks = vec![t];
        play(&mut a, 0.0, 500.0);
        let sent = a.hub.outs.0.lock().unwrap().sent.clone();
        assert_eq!(sent, vec![("No Such Port".to_string(), vec![0xF0, 7, 0xF7]), ("No Such Port".to_string(), vec![200])]);
        assert_eq!(a.screens.current, 4, "the screenset event switched screensets");
        // a locate (a long jump) isn't playback
        a.hub.outs.0.lock().unwrap().sent.clear();
        play(&mut a, 0.0, 100000.0);
        assert!(a.hub.outs.0.lock().unwrap().sent.is_empty());
    }
}
