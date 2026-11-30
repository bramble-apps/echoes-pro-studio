//! Environment extras of the score-10 round: the free-standing channel strip objects (Input,
//! Bus and the automatic Preview strip), what Reassign Track lists, controller names for the
//! fader's Control pop-up, the delay line's milliseconds, the tempo fader (recording tempo
//! changes and the Tempo List switched off while it is moved) and the chord memorizer's
//! inverted key colours. Project data only; no Tracks-area state.

use crate::environment::{Env, Id, Kind, Obj};
use crate::events::PPQ as PPQ_TICKS;

/// STRIP_TYPES indices.
pub const INPUT: i32 = 1;
pub const BUS: i32 = 5;
pub const AUX: i32 = 2;
pub const OUTPUT: i32 = 4;
/// The preview channel strip (made by Studio in each project, like Logic's).
pub const PREVIEW: i32 = 7;

/// Input, Bus and Preview strips belong to no track.
pub fn free_type(ty: i32) -> bool {
    matches!(ty, INPUT | BUS | PREVIEW | crate::envmore::MASTER | AUX | OUTPUT)
}

pub fn is_free_strip(o: &Obj) -> bool {
    o.kind == Kind::ChannelStrip && free_type(o.p("type"))
}

pub fn is_preview(o: &Obj) -> bool {
    o.kind == Kind::ChannelStrip && o.p("type") == PREVIEW
}

/// An Input strip's hardware input pop-up.
pub const INPUT_CHOICES: &[&str] = &["Off", "Input 1", "Input 2", "Input 1-2"];

/// An Input strip that takes a hardware input: the audio track whose channel strip (plug-ins,
/// sends before or after the fader, fader) it plays through, and the input (0 Input 1, 1 Input 2,
/// 2 Input 1-2). The strip hears the input whether or not the song plays.
pub fn input_strip_feed(o: &Obj) -> Option<(usize, usize)> {
    (o.kind == Kind::ChannelStrip && o.p("type") == INPUT && o.p("inp") > 0 && o.p("trk") >= 0).then(|| (o.p("trk") as usize, o.p("inp") as usize - 1))
}

/// The preview channel strip's effect pop-up (an insert on the auditioned audio).
pub const PREVIEW_FX: &[&str] = &["None", "Chorus", "Flanger", "Reverb"];

/// Changing a Touch Tracks row: the grey row after it (a key with no row of its own plays the row
/// before it, transposed) shows its own previous value, so it keeps playing as it did.
pub fn touch_row_changed(o: &mut Obj, n: u8, new: &crate::environment::TouchRow) {
    if let Some(old) = o.touch_row(n) {
        if n < 127 && o.touch_row(n + 1).is_none() && &old != new {
            let mut keep = old.clone();
            keep.transpose += 1;
            o.set_touch_row(n + 1, Some(&keep));
        }
    }
    o.set_touch_row(n, Some(new));
}

/// A Touch Tracks Delay as the note value it equals (an index into DIVS) when it is exactly one.
pub fn touch_delay_value(ticks: i32) -> Option<usize> {
    if ticks <= 0 {
        return None;
    }
    delay_division(ticks)
}

/// The upper of several cables (parallel connections or a selection): the one leaving the
/// highest object, then the lowest outlet.
pub fn upper_cable(env: &Env, cables: &[crate::environment::Cable]) -> Option<crate::environment::Cable> {
    cables.iter().copied().min_by(|a, b| {
        let ya = |c: &crate::environment::Cable| env.obj(c.from).map_or(0.0, |o| o.y);
        ya(a).total_cmp(&ya(b)).then(a.outlet.cmp(&b.outlet))
    })
}

/// The MIDI Click object's port choice that plays the click notes on the computer's own speaker.
pub const SPEAKER: &str = "Internal Speaker";

/// A click note as a short tone for the internal speaker: stereo samples at `rate` (the note's
/// pitch, its velocity as loudness, 40 ms with a fast decay).
pub fn click_tone(note: u8, vel: u8, rate: u32) -> Vec<f32> {
    let freq = 440.0 * 2f32.powf((note as f32 - 69.0) / 12.0);
    let n = (rate as f32 * 0.04) as usize;
    let amp = 0.4 * vel as f32 / 127.0;
    (0..n).flat_map(|i| {
        let t = i as f32 / rate as f32;
        let v = (t * freq * std::f32::consts::TAU).sin() * amp * (1.0 - i as f32 / n as f32).powi(2);
        [v, v]
    }).collect()
}

/// An output pair's name by index ("Output 3-4").
pub fn pair_name(p: u16) -> String {
    format!("Output {}-{}", p * 2 + 1, p * 2 + 2)
}

/// Is the object on the Environment's Mixer layer? (Every channel strip option works only there;
/// strips on other layers are the reduced fader / Mute / Solo remotes.)
pub fn on_mixer_layer(env: &Env, o: &Obj) -> bool {
    env.layers.get(o.layer).is_some_and(|l| l == "Mixer")
}

pub fn is_master(o: &Obj) -> bool {
    o.kind == Kind::ChannelStrip && o.p("type") == crate::envmore::MASTER
}

/// The channel strip options that only the Mixer layer's objects offer.
pub fn mixer_only(key: &str) -> bool {
    matches!(key, "eqs" | "ins" | "sends" | "io" | "dev" | "midich" | "flex" | "qref")
}

/// Flex Mode pop-up of a channel strip.
pub const FLEX_MODES: &[&str] = &["Off", "Monophonic", "Slicing", "Rhythmic", "Polyphonic", "Tempophone", "Speed (Varispeed)", "Automatic"];

/// Makes a free-standing strip of `ty` (Input, Bus) on `layer`.
pub fn new_free_strip(env: &mut Env, layer: usize, x: f32, y: f32, ty: i32) -> Id {
    let id = env.add(Kind::ChannelStrip, layer, x, y);
    let o = env.obj_mut(id).unwrap();
    o.set("type", ty);
    o.name = match ty {
        INPUT => "Input",
        BUS => "Bus",
        _ => "Preview",
    }
    .into();
    // (an Input or Preview strip is not a track's destination)
    o.assignable = ty == BUS;
    id
}

/// The audio channel strip with the highest number (its track), not counting free strips.
pub fn highest_audio_strip(env: &Env) -> Option<&Obj> {
    env.objects.iter().filter(|o| o.kind == Kind::ChannelStrip && o.p("type") == 0).max_by_key(|o| o.p("trk"))
}

pub fn preview_strip(env: &Env) -> Option<&Obj> {
    env.objects.iter().find(|o| is_preview(o))
}

/// Logic makes the preview channel strip in each project, right of the highest audio strip. A
/// deleted one is not made again (the Physical Input remembers it was made). Returns it.
pub fn ensure_preview(env: &mut Env) -> Option<Id> {
    if let Some(o) = preview_strip(env) {
        return Some(o.id);
    }
    let pi = env.find(Kind::PhysicalInput)?;
    if env.obj(pi)?.p("prev_made") == 1 {
        return None;
    }
    let (layer, x, y) = match highest_audio_strip(env) {
        Some(h) => (h.layer, h.x + h.w + 6.0, h.y),
        None => (env.layers.iter().position(|l| l == "Mixer").unwrap_or(4), 20.0, 20.0),
    };
    let id = new_free_strip(env, layer, x, y, PREVIEW);
    env.obj_mut(pi)?.set("prev_made", 1);
    Some(id)
}

/// The strip that plays audio auditioned in the Project Audio Browser and Audio File Editor:
/// the preview strip, or after it was deleted the highest-numbered audio strip.
pub fn preview_target(env: &Env) -> Option<&Obj> {
    preview_strip(env).or_else(|| highest_audio_strip(env))
}

/// A free strip's fader (Logic's 0–127: 90 is 0 dB) as a gain.
pub fn logic_gain(v: i32) -> f32 {
    let v = v.clamp(0, 127) as f32;
    if v <= 0.5 {
        0.0
    } else if v >= 90.0 {
        10f32.powf((v - 90.0) * 6.0 / 37.0 / 20.0)
    } else {
        (v / 90.0).powi(2)
    }
}

/// The gain preview audio plays at: the target strip's own fader and mute (a track strip's volume
/// is the track's, so it is unity here).
pub fn preview_gain(env: &Env) -> f32 {
    match preview_target(env) {
        Some(o) if is_preview(o) => {
            if o.on("mute") {
                0.0
            } else {
                logic_gain(o.p("vol"))
            }
        }
        _ => 1.0,
    }
}

/// A channel strip object whose MIDI Channel is set takes Control 7 (volume) and 10 (pan) on that
/// channel as its own (true: used). Strips of tracks pass the events on instead.
pub fn strip_midi_control(o: &mut Obj, ch: u8, cc: u8, val: u8) -> bool {
    let mc = o.p("midich");
    if o.kind != Kind::ChannelStrip || mc == 0 || ch as i32 + 1 != mc || !is_free_strip(o) {
        return false;
    }
    match cc {
        7 => o.set("vol", val as i32),
        10 => o.set("pan", val as i32),
        _ => return false,
    }
    true
}

// ---- Reassign Track ----

/// One entry of the Reassign Track shortcut menu's Environment part.
#[derive(Clone, Debug, PartialEq)]
pub struct Target {
    pub id: Id,
    /// A multi-instrument's subchannel (1–16); None: the object itself.
    pub sub: Option<u8>,
    pub kind: Kind,
    pub name: String,
}

pub fn sub_assignable(o: &Obj, n: u8) -> bool {
    o.params.get(&format!("s{n}.assign")).copied().unwrap_or(1) != 0
}

pub fn set_sub_assignable(o: &mut Obj, n: u8, on: bool) {
    o.params.insert(format!("s{n}.assign"), on as i32);
}

/// Every object a track can be reassigned to: all object types with Assignable on (instruments,
/// mapped instruments, multi-instruments by their assignable subchannels, GM mixers, touch
/// tracks, aliases, macros, channel strips), in the order of the Kind list, then by name.
pub fn assignable_targets(env: &Env) -> Vec<Target> {
    let mut v = Vec::new();
    for o in env.objects.iter().filter(|o| o.assignable && !env.hidden_in_macro(o.id)) {
        if o.kind == Kind::MultiInstrument {
            for n in 1..=16u8 {
                if sub_assignable(o, n) {
                    v.push(Target { id: o.id, sub: Some(n), kind: o.kind, name: format!("{} ({n})", o.name) });
                }
            }
        } else {
            v.push(Target { id: o.id, sub: None, kind: o.kind, name: o.name.clone() });
        }
    }
    v.sort_by(|a, b| (a.kind, a.name.to_lowercase(), a.sub).cmp(&(b.kind, b.name.to_lowercase(), b.sub)));
    v
}

// ---- fader Control names ----

/// The controller names of the fader's Control pop-up (the GM mixer's too).
pub fn control_name(n: i32) -> String {
    let name = match n {
        0 => "Bank Select MSB",
        1 => "Modulation Wheel",
        2 => "Breath",
        4 => "Foot Controller",
        5 => "Portamento Time",
        6 => "Data Entry MSB",
        7 => "Volume",
        8 => "Balance",
        10 => "Pan",
        11 => "Expression",
        12 => "Effect Control 1",
        13 => "Effect Control 2",
        32 => "Bank Select LSB",
        38 => "Data Entry LSB",
        64 => "Sustain Pedal",
        65 => "Portamento",
        66 => "Sostenuto",
        67 => "Soft Pedal",
        68 => "Legato Footswitch",
        69 => "Hold 2",
        70 => "Sound Variation",
        71 => "Resonance",
        72 => "Release Time",
        73 => "Attack Time",
        74 => "Brightness",
        91 => "Reverb Send",
        92 => "Tremolo",
        93 => "Chorus Send",
        94 => "Detune",
        95 => "Phaser",
        96 => "Data Increment",
        97 => "Data Decrement",
        98 => "NRPN LSB",
        99 => "NRPN MSB",
        100 => "RPN LSB",
        101 => "RPN MSB",
        120 => "All Sound Off",
        121 => "Reset All Controllers",
        122 => "Local Control",
        123 => "All Notes Off",
        124 => "Omni Off",
        125 => "Omni On",
        126 => "Mono On",
        127 => "Poly On",
        _ => return format!("{n}"),
    };
    format!("{n}  {name}")
}

/// A controller's short label for the GM mixer's legend (its first letters, without the number).
pub fn control_short(n: i32) -> String {
    let full = control_name(n);
    match full.split_once("  ") {
        Some((_, name)) => name.chars().take(4).collect(),
        None => full,
    }
}

// ---- delay line ----

pub fn ticks_to_ms(ticks: i32, bpm: f64) -> f64 {
    ticks as f64 / PPQ_TICKS as f64 * 60_000.0 / bpm.max(1.0)
}

pub fn ms_to_ticks(ms: f64, bpm: f64) -> i32 {
    (ms * bpm.max(1.0) / 60_000.0 * PPQ_TICKS as f64).round().max(1.0) as i32
}

/// The delay in note divisions (index into DIVS) when it is exactly one.
pub fn delay_division(ticks: i32) -> Option<usize> {
    (0..crate::environment::DIVS.len()).find(|&i| crate::environment::div_ticks(i) as i32 == ticks)
}

// ---- tempo fader ----

/// The meta event of the tempo fader and its value → tempo (value + 50, 50–177 bpm).
pub const TEMPO_META: u8 = 100;

pub fn tempo_bpm(val: i32) -> f64 {
    val.clamp(0, 127) as f64 + 50.0
}

/// Makes a fader the Tempo fader as Logic's inspector shows it: input pitch bend, output the
/// tempo meta event; the Value as bpm.
pub fn make_tempo_fader(o: &mut Obj) {
    o.set("in_t", 5);
    o.set("in_ch", 1);
    o.set("out_t", 6);
    o.set("out_d1", TEMPO_META as i32);
    o.set("as", 6);
    o.set("val", 70);
}

/// Replaces the original tempo changes only where new ones were recorded (from the first to the
/// last new change); the rest of the Tempo List stays.
pub fn merge_recorded(map: &mut Vec<(u32, f64)>, rec: &[(u32, f64)]) {
    let (Some(first), Some(last)) = (rec.iter().map(|r| r.0).min(), rec.iter().map(|r| r.0).max()) else { return };
    let base = map.first().map_or(rec[0].1, |m| m.1);
    map.retain(|m| m.0 < first || m.0 > last);
    map.extend(rec.iter().copied());
    map.sort_by_key(|m| m.0);
    map.dedup_by(|b, a| a.0 == b.0 && {
        a.1 = b.1;
        true
    });
    if map.first().is_none_or(|m| m.0 > 0) {
        map.insert(0, (0, base));
    }
}

/// The tempo fader's state while the song runs: moving it while playing or recording switches the
/// Tempo List off (the fader's tempo holds) until the song stops; while recording, its moves are
/// kept to be written into the Tempo List then.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TempoFader {
    pub override_bpm: Option<f64>,
    pub rec: Vec<(u32, f64)>,
}

impl TempoFader {
    /// A move at song position `pos`. Returns true when the Tempo List is now off (running).
    pub fn moved(&mut self, running: bool, recording: bool, pos: u32, bpm: f64) -> bool {
        if !running {
            return false;
        }
        self.override_bpm = Some(bpm);
        if recording {
            self.rec.push((pos, bpm));
        }
        true
    }

    /// The song stopped: the recorded changes go into the Tempo List, which is back on. True
    /// when something was on.
    pub fn stopped(&mut self, map: &mut Vec<(u32, f64)>) -> bool {
        let was = self.override_bpm.take().is_some();
        if !self.rec.is_empty() {
            let rec = std::mem::take(&mut self.rec);
            merge_recorded(map, &rec);
        }
        was
    }
}

// ---- chord memorizer ----

/// The bottom keyboard's key colours: the chord's notes show inverted (a white key dark, a black
/// key light).
pub fn inverted_key(black: bool, lit: bool) -> (u8, bool) {
    // (grey level, is accent): a lit key is shown with the opposite shade to its normal one
    match (black, lit) {
        (false, false) => (255, false),
        (true, false) => (0, false),
        (false, true) => (30, true),
        (true, true) => (235, true),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preview_made_once_right_of_highest_audio() {
        let mut e = Env::new();
        let a = e.add(Kind::ChannelStrip, 4, 20.0, 20.0);
        e.obj_mut(a).unwrap().set("trk", 0);
        let b = e.add(Kind::ChannelStrip, 4, 86.0, 20.0);
        e.obj_mut(b).unwrap().set("trk", 3);
        let p = ensure_preview(&mut e).unwrap();
        let (bx, bw) = (e.obj(b).unwrap().x, e.obj(b).unwrap().w);
        assert!(e.obj(p).unwrap().x > bx + bw - 1.0);
        assert_eq!(ensure_preview(&mut e), Some(p));
        assert!(!e.obj(p).unwrap().assignable);
        // deleted: not made again, the highest audio strip plays the preview
        e.delete(&[p]);
        assert_eq!(ensure_preview(&mut e), None);
        assert_eq!(preview_target(&e).unwrap().id, b);
        assert_eq!(preview_gain(&e), 1.0);
        // and it survives saving
        let e2 = Env::from_text(&e.to_text()).unwrap();
        let mut e2 = e2;
        assert_eq!(ensure_preview(&mut e2), None);
    }

    #[test]
    fn preview_volume_and_midi_channel() {
        let mut e = Env::new();
        let p = ensure_preview(&mut e).unwrap();
        e.obj_mut(p).unwrap().set("vol", 0);
        assert_eq!(preview_gain(&e), 0.0);
        let o = e.obj_mut(p).unwrap();
        o.set("vol", 90);
        assert!((preview_gain(&e) - 1.0).abs() < 1e-6);
        let o = e.obj_mut(p).unwrap();
        assert!(!strip_midi_control(o, 2, 7, 50));
        o.set("midich", 3);
        assert!(strip_midi_control(o, 2, 7, 50));
        assert_eq!(o.p("vol"), 50);
        assert!(!strip_midi_control(o, 1, 7, 10));
    }

    #[test]
    fn a_changed_touch_row_leaves_the_grey_row_after_it_as_it_was() {
        use crate::environment::TouchRow;
        let mut e = Env::new();
        let id = e.add(Kind::TouchTracks, 3, 0.0, 0.0);
        let o = e.obj_mut(id).unwrap();
        let r = TouchRow { region: Some((0, 1)), name: "A".into(), group: 0, transpose: 0, velocity: 0, trigger: 0, start: 0, delay: 0 };
        o.set_touch_row(60, Some(&r));
        let mut changed = r.clone();
        changed.trigger = 2;
        touch_row_changed(o, 60, &changed);
        assert_eq!(o.touch_row(60).unwrap().trigger, 2);
        let kept = o.touch_row(61).unwrap();
        assert_eq!((kept.trigger, kept.transpose), (0, 1), "its own previous value, still a semitone up");
        // a row that is not followed by a grey one makes no extra row
        let mut again = changed.clone();
        again.group = 3;
        touch_row_changed(o, 60, &again);
        assert_eq!(o.touch_row(61).unwrap().trigger, 0);
        assert!(o.touch_row(62).is_none());
        assert_eq!(touch_delay_value(960), delay_division(960));
        assert_eq!(touch_delay_value(0), None);
    }

    #[test]
    fn click_tone_is_a_short_decaying_beep() {
        let t = click_tone(81, 100, 44100);
        assert!((1763..=1764).contains(&(t.len() / 2)));
        assert!(t.iter().any(|x| x.abs() > 0.05));
        assert!(t[t.len() - 2].abs() < 0.01);
        assert!(click_tone(81, 1, 44100).iter().all(|x| x.abs() < 0.01));
    }

    #[test]
    fn select_cable_destination_follows_the_upper_cable() {
        let mut e = Env::new();
        let hi = e.add(Kind::Monitor, 3, 0.0, 10.0);
        let lo = e.add(Kind::Monitor, 3, 0.0, 90.0);
        let (a, b) = (e.add(Kind::Monitor, 3, 200.0, 0.0), e.add(Kind::Monitor, 3, 200.0, 50.0));
        e.connect_next(lo, b);
        e.connect_next(hi, a);
        let all: Vec<_> = e.cables.clone();
        assert_eq!(upper_cable(&e, &all).unwrap().to, a);
        assert!(upper_cable(&e, &[]).is_none());
    }

    #[test]
    fn an_input_strip_feeds_a_track_strip() {
        let mut e = Env::new();
        let id = new_free_strip(&mut e, 4, 0.0, 0.0, INPUT);
        assert_eq!(input_strip_feed(e.obj(id).unwrap()), None);
        let o = e.obj_mut(id).unwrap();
        o.set("inp", 3);
        o.set("trk", 2);
        assert_eq!(input_strip_feed(o), Some((2, 2)));
        o.set("type", BUS);
        assert_eq!(input_strip_feed(o), None);
    }

    #[test]
    fn strip_options_belong_to_the_mixer_layer() {
        let mut e = Env::new();
        let mixer = e.layers.iter().position(|l| l == "Mixer").unwrap();
        let on = e.add(Kind::ChannelStrip, mixer, 0.0, 0.0);
        let off = e.add(Kind::ChannelStrip, 3, 0.0, 0.0);
        assert!(on_mixer_layer(&e, e.obj(on).unwrap()));
        assert!(!on_mixer_layer(&e, e.obj(off).unwrap()));
        assert!(["eqs", "dev", "flex", "midich", "qref"].iter().all(|k| mixer_only(k)));
        assert!(!mixer_only("vol") && !mixer_only("mute"));
        // the master strip belongs to no track
        e.obj_mut(on).unwrap().set("type", crate::envmore::MASTER);
        assert!(is_master(e.obj(on).unwrap()) && is_free_strip(e.obj(on).unwrap()));
        assert_eq!(pair_name(1), "Output 3-4");
    }

    #[test]
    fn reassign_lists_assignable_objects_and_subchannels() {
        let mut e = Env::new();
        let i = e.add(Kind::Instrument, 3, 0.0, 0.0);
        let hidden = e.add(Kind::Instrument, 3, 0.0, 0.0);
        e.obj_mut(hidden).unwrap().assignable = false;
        let m = e.add(Kind::MultiInstrument, 3, 0.0, 0.0);
        set_sub_assignable(e.obj_mut(m).unwrap(), 4, false);
        let g = e.add(Kind::GmMixer, 3, 0.0, 0.0);
        e.obj_mut(g).unwrap().assignable = true;
        let t = assignable_targets(&e);
        assert!(t.iter().any(|x| x.id == i && x.sub.is_none()));
        assert!(!t.iter().any(|x| x.id == hidden));
        assert_eq!(t.iter().filter(|x| x.id == m).count(), 15);
        assert!(!t.iter().any(|x| x.id == m && x.sub == Some(4)));
        assert!(t.iter().any(|x| x.id == g));
    }

    #[test]
    fn vector_fader_follows_incoming_vert_and_horz() {
        use crate::environment::{Clock, Ev};
        let mut e = Env::new();
        let f = e.add(Kind::Fader, 3, 0.0, 0.0);
        let o = e.obj_mut(f).unwrap();
        o.set("style", 11);
        o.set("in_t", 2);
        o.set("in_ch", 1);
        o.set("in_d1", 16);
        o.set("out_t", 2);
        o.set("out_ch", 1);
        o.set("out_d1", 17);
        let c = Clock { ms: 0.0, bpm: 120.0, playing: false, song: 0.0 };
        e.deliver(f, Ev::new(0xB0, 0, 16, 90), c);
        e.deliver(f, Ev::new(0xB0, 0, 17, 33), c);
        e.deliver(f, Ev::new(0xB0, 0, 18, 5), c);
        let o = e.obj(f).unwrap();
        assert_eq!((o.p("val"), o.p("val2")), (90, 33));
    }

    #[test]
    fn delay_in_ms_and_divisions() {
        assert!((ticks_to_ms(PPQ_TICKS as i32, 120.0) - 500.0).abs() < 1e-9);
        assert_eq!(ms_to_ticks(500.0, 120.0), PPQ_TICKS as i32);
        assert_eq!(delay_division(PPQ_TICKS as i32), Some(3));
        assert_eq!(delay_division(7), None);
        assert_eq!(control_name(7), "7  Volume");
        assert_eq!(control_name(3), "3");
        assert_eq!(control_short(10), "Pan");
        assert_eq!(control_short(91), "Reve");
    }

    #[test]
    fn tempo_fader_records_and_disables_list() {
        let mut o = Obj::new(1, Kind::Fader, 2, 0.0, 0.0);
        make_tempo_fader(&mut o);
        assert_eq!((o.p("in_t"), o.p("out_t"), o.p("out_d1")), (5, 6, 100));
        let mut f = TempoFader::default();
        assert!(!f.moved(false, false, 0, 100.0));
        assert!(f.moved(true, true, 960, 140.0));
        assert!(f.moved(true, true, 1920, 150.0));
        assert_eq!(f.override_bpm, Some(150.0));
        let mut map = vec![(0, 120.0), (480, 90.0), (960, 100.0), (2400, 110.0), (5000, 80.0)];
        assert!(f.stopped(&mut map));
        // the original changes between the first and last recorded one are replaced; others stay
        assert_eq!(map, vec![(0, 120.0), (480, 90.0), (960, 140.0), (1920, 150.0), (2400, 110.0), (5000, 80.0)]);
        assert!(!f.stopped(&mut map));
        assert_eq!(f.override_bpm, None);
    }
}
