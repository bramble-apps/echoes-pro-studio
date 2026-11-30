//! Smart Controls (Y), as Logic's: the selected track's screen controls in a layout chosen for
//! its patch (Keyboard, Synthesizer, Drums, Orchestral, Guitar & Bass, Audio Effects…), each
//! control mapped to one or more channel strip or plug-in parameters with a range, and the
//! Channel EQ's curve at the right (a click opens it). The header has the Smart Controls
//! Inspector button, Track / Master (the Stereo Out's effects), the routing destination shown
//! (the track, or an aux it sends to), Compare (the edits against the settings as they were) and
//! the Arpeggiator (its button and menu: note order, rate, octave range, latch, note length,
//! velocity). The inspector chooses the layout, shows and edits the selected control's mappings
//! (parameter, range, Add Mapping, Learn) and its external assignment (Learn, then move a MIDI
//! controller). Window ▸ Open Smart Controls shows it as a window.

#[allow(unused_imports)]
use crate::menuscroll::{PopupFit as _, ResponseFit as _, UiFit as _};
use std::collections::HashMap;

use egui::{pos2, vec2, Align2, Color32, Pos2, Rect, Sense, Stroke, Vec2};

use crate::app::App;
use crate::arp;
use crate::look;

/// The key commands and menu items this file runs.
pub const COMMANDS: &[&str] = &[
    "Toggle Track Master View", "Cycle Through Routing Destination Views", "Cycle Through Subviews", "Add Mapping", "Learn Parameter Mapping", "Learn External Assignment",
    "Show Smart Controls", "Open Smart Controls", "Open Smart Controls…", "Toggle Channel Strip Arpeggiator",
    "Map all Controls", "Map all Unmapped Controls", "Copy Mapping", "Paste Mapping", "Copy All Mappings", "Paste Mappings", "Delete Mapping", "Automatic Smart Controls",
];

/// What a screen control moves.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Target {
    Volume,
    Pan,
    /// A send's level (index in the track's sends).
    Send(usize),
    /// A Channel EQ band's gain.
    EqGain(usize),
    /// The instrument's parameter (id).
    Instrument(u32),
    /// An Audio FX's parameter: insert index, parameter id (on the view's strip).
    Effect(usize, u32),
    /// Non-automatable ▸ Main ▸ Articulation ID: the track's live articulation (artic.rs).
    Articulation,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Mapping {
    pub target: Target,
    /// The range used, as shares of the parameter's range (lo > hi: inverted).
    pub lo: f32,
    pub hi: f32,
    /// The parameter mapping graph (Scaling): the control's value through it first.
    pub graph: crate::scgraph::Graph,
}

impl Mapping {
    pub fn new(target: Target) -> Mapping {
        Mapping { target, lo: 0.0, hi: 1.0, graph: Default::default() }
    }
    /// The parameter's share for the control at `v` (0..1).
    pub fn param_share(&self, v: f32) -> f32 {
        self.lo + (self.hi - self.lo) * self.graph.apply(v.clamp(0.0, 1.0))
    }
    /// The control's value (0..1) for the parameter's share.
    pub fn control_value(&self, share: f32) -> f32 {
        if (self.hi - self.lo).abs() < 1e-6 { 0.0 } else { self.graph.inverse(((share - self.lo) / (self.hi - self.lo)).clamp(0.0, 1.0)) }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Knob,
    Button,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Control {
    pub label: String,
    pub kind: Kind,
    pub maps: Vec<Mapping>,
    /// External assignment: a MIDI controller number.
    pub cc: Option<u8>,
}

/// Layouts as Logic 13's Layout pop-up lists them (the Mac's LAYOUTS.txt, 2026-11-23): name,
/// knobs, buttons. The first `APP_LAYOUTS` are the main list, the rest are under App Layouts.
/// Control counts: the number in the name (Modern Black 66: two rows of six; 2 Tab: two tabs of
/// eight); the named ones 8 + 2 until the Mac's captures of each layout give theirs.
pub const LAYOUTS: &[(&str, usize, usize)] = &[
    ("Acoustic Drums", 8, 2),
    ("Aux Channel", 10, 2),
    ("British Combo", 8, 2),
    ("Classic Bass Amp", 8, 2),
    ("Electric Piano 12", 12, 0),
    ("Electric Piano 8", 8, 0),
    ("Electronic Drums 10", 10, 0),
    ("General Audio 12", 12, 0),
    ("General Audio 8", 8, 0),
    ("General Aux 12", 12, 0),
    ("Generic Black 12", 12, 0),
    ("Generic Black 8", 8, 0),
    ("Generic Wood 12", 12, 0),
    ("Generic Wood 8", 8, 0),
    ("Mellotron", 8, 2),
    ("Modern Black 12", 12, 0),
    ("Modern Black 66", 12, 0),
    ("Modern Black 8", 8, 0),
    ("Modern Synth 12", 12, 0),
    ("Modern Synth 2 Tab", 16, 0),
    ("Modern Synth 8", 8, 0),
    ("Vintage B3 Organ", 8, 2),
    ("Vintage Clav", 8, 2),
    ("Vintage Synth 12", 12, 0),
    ("Vintage Synth 8", 8, 0),
    ("Acoustic Bass", 8, 2),
    ("Acoustic Guitar", 8, 2),
    ("Acoustic Piano", 8, 2),
    ("Aux Channel Default", 10, 2),
    ("Black Panel Combo", 8, 2),
    ("Brass", 8, 2),
    ("British Stack", 8, 2),
    ("Choir", 8, 2),
    ("Drum Channel", 8, 2),
    ("Electric Bass", 8, 2),
    ("Electric Bass Fretless", 8, 2),
    ("Electric Guitar", 8, 2),
    ("Electronic Drums 12", 12, 0),
    ("General Audio", 10, 2),
    ("General Audio 10", 10, 0),
    ("General Audio Default", 10, 2),
    ("Generic Black 6", 6, 0),
    ("Generic Wood 6", 6, 0),
    ("Harp", 8, 2),
    ("Harpsichord", 8, 2),
    ("High Octane Stack", 8, 2),
    ("Master Channel", 10, 2),
    ("Master Channel Basic", 10, 2),
    ("Modern Black 10", 10, 0),
    ("Modern Black 2 Tab", 16, 0),
    ("Modern Synth 10", 10, 0),
    ("Modern Synth 6", 6, 0),
    ("Orchestral Percussion", 8, 2),
    ("Pawnshop Combo", 8, 2),
    ("Pipe Organ", 8, 2),
    ("Pop Brass Keyswitch", 8, 2),
    ("Pop Brass Main", 8, 2),
    ("Pop Brass Tabbed", 8, 2),
    ("Pop Horns Keyswitch", 8, 2),
    ("Pop Horns Main", 8, 2),
    ("Pop Horns Tabbed", 8, 2),
    ("Pop Strings Keyswitch", 8, 2),
    ("Pop Strings Main", 8, 2),
    ("Pop Strings Tabbed", 8, 2),
    ("Small Tweed Combo", 8, 2),
    ("Soundscape 10", 10, 0),
    ("Soundscape 12", 12, 0),
    ("Soundscape 6", 6, 0),
    ("Soundscape 8", 8, 0),
    ("Strings", 8, 2),
    ("Vintage Synth 10", 10, 0),
    ("Vintage Synth 6", 6, 0),
    ("Woodwind", 8, 2),
    ("World Instrument", 8, 2),
    ("World Percussion", 8, 2),
];

/// Where App Layouts start in LAYOUTS.
pub const APP_LAYOUTS: usize = 25;

/// The broad kind of a Logic layout (the parameters it looks for first, its panel).
pub fn layout_kind(name: &str) -> &'static str {
    // (Studio's own kinds name themselves)
    if let Some(k) = ["Audio Effects", "Master Effects", "Synthesizer", "Keyboard", "Drums", "Orchestral", "Guitar & Bass", "Basic", "Faders"].into_iter().find(|k| *k == name) {
        return k;
    }
    let n = name.to_lowercase();
    let has = |w: &[&str]| w.iter().any(|x| n.contains(x));
    if has(&["aux", "general audio", "master channel"]) {
        if n.contains("master") { "Master Effects" } else { "Audio Effects" }
    } else if has(&["drum", "percussion"]) {
        "Drums"
    } else if has(&["piano", "b3", "organ", "clav", "mellotron", "harpsichord"]) {
        "Keyboard"
    } else if has(&["synth", "soundscape"]) {
        "Synthesizer"
    } else if has(&["brass", "horns", "strings", "woodwind", "choir", "harp", "orchestral"]) {
        "Orchestral"
    } else if has(&["bass", "guitar", "combo", "stack"]) {
        "Guitar & Bass"
    } else {
        "Basic"
    }
}

/// Which routing destination the Smart Controls show.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum View {
    Track(usize),
    Aux(usize),
    Master,
}

impl View {
    /// The mixer strip id (mixstate).
    pub fn strip(self) -> usize {
        match self {
            View::Track(t) => t,
            View::Aux(k) => crate::mixer::AUX + k,
            View::Master => crate::mixstate::MASTER,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Screen {
    pub layout: usize,
    pub controls: Vec<Control>,
    /// The page shown (Cycle Through Subviews), when the plug-in parameters run over a page.
    pub subview: usize,
    /// Compare: the values as saved (before the first edit), the edits while comparing.
    pub saved: Option<Vec<(Target, f32)>>,
    pub edited: Option<Vec<(Target, f32)>>,
    pub comparing: bool,
    /// The sound the screen was made for (a new patch makes a new screen).
    pub sound: String,
}

#[derive(Default)]
pub struct State {
    pub screens: HashMap<View, Screen>,
    /// Master view (the Stereo Out) instead of the track.
    pub master: bool,
    /// An aux the track sends to, shown instead of the track (its index in the aux list).
    pub dest: Option<usize>,
    pub inspector: bool,
    pub selected: usize,
    /// Learning: the next parameter moved maps to this control (the values when Learn began).
    pub learn: Option<(View, usize, Vec<(Target, f32)>)>,
    /// Learning an external assignment: the next MIDI controller moved is assigned.
    pub learn_cc: Option<(View, usize)>,
    pub window: bool,
    /// The tracks' Arpeggiators.
    pub arps: HashMap<usize, arp::Settings>,
    /// A drag on a channel control has its undo step.
    drag_step: bool,
    /// The pane's rect (its key commands under the pointer).
    pub rect: Option<Rect>,
    /// The parameter mapping graph window (scgraph.rs).
    pub graph: crate::scgraph::State,
    /// Copy Mapping / Copy All Mappings.
    pub map_clip: Option<Vec<Mapping>>,
    /// A screen control's shortcut menu (Control-click): the view, the control, where.
    ctx_menu: Option<(View, usize, egui::Pos2)>,
    /// The subtrack whose pane shows its summing stack main track's controls (scmain.rs).
    pub main_for: Option<usize>,
    /// The menu bar's EQ button: the pane shows the Channel EQ instead of the controls.
    pub eq_view: bool,
    /// An EQ view gesture is under way (its undo step taken: sceq.rs).
    pub eq_gesture: bool,
}

/// The view the pane shows for the selected track.
pub fn view(app: &App) -> Option<View> {
    if app.sc.master {
        return Some(View::Master);
    }
    let t = app.selected_track.filter(|t| app.project.as_ref().is_some_and(|p| *t < p.tracks.len()))?;
    if let Some(k) = app.sc.dest.filter(|k| *k < app.auxes.len()) {
        return Some(View::Aux(k));
    }
    // (Main Track Smart Controls chosen on a summing stack subtrack: scmain.rs)
    if let Some(m) = crate::scmain::redirect(app, t) {
        return Some(View::Track(m));
    }
    Some(View::Track(t))
}

/// A parameter: name, range, default, unit, value now.
#[derive(Clone, Debug)]
pub struct ParamInfo {
    pub name: String,
    pub min: f32,
    pub max: f32,
    pub default: f32,
    pub unit: lg_dsp::Unit,
    pub value: f32,
}

fn effect_list(app: &App, v: View) -> Vec<(usize, String, Vec<lg_dsp::Param>, Vec<f32>)> {
    let s = v.strip();
    let plugins = crate::mixstate::inserts(app, s);
    let e = app.engine.lock().ok();
    plugins.iter().enumerate().filter_map(|(k, u)| {
        let (params, values) = match e.as_ref().and_then(|e| e.effect_params(crate::mixer::fx_strip(s), k)) {
            Some(x) => x,
            None => {
                let mut fx = crate::units::effect(&u.name, crate::audio::rate() as f32)?;
                if !u.params.is_empty() {
                    fx.load_floats(&u.params);
                }
                let params = fx.params().to_vec();
                let values = params.iter().map(|p| fx.get(p.id)).collect();
                (params, values)
            }
        };
        Some((k, u.name.clone(), params, values))
    }).collect()
}

/// Every parameter a control on view `v` can map: (target, path, info).
pub fn parameters(app: &App, v: View) -> Vec<(Target, String, ParamInfo)> {
    let mut out = Vec::new();
    let info = |name: &str, min: f32, max: f32, default: f32, unit, value| ParamInfo { name: name.into(), min, max, default, unit, value };
    if let View::Track(t) = v {
        let (vol, pan) = app.project.as_ref().and_then(|p| p.tracks.get(t)).map(|tr| (tr.volume_db, tr.pan)).unwrap_or((0.0, 0.0));
        out.push((Target::Volume, "Channel Strip ▸ Volume".into(), info("Volume", -60.0, 6.0, 0.0, lg_dsp::Unit::Db, vol)));
        out.push((Target::Pan, "Channel Strip ▸ Pan".into(), info("Pan", -1.0, 1.0, 0.0, lg_dsp::Unit::Pan, pan)));
        for (k, s) in app.sends.get(&t).into_iter().flatten().enumerate() {
            out.push((Target::Send(k), format!("Channel Strip ▸ Send {} (Bus {})", k + 1, s.bus + 1), info(&format!("Send {}", k + 1), -60.0, 6.0, -10.0, lg_dsp::Unit::Db, s.level_db)));
        }
        let eq = app.eqs.get(&t).copied().unwrap_or_default();
        for (b, name) in [(1usize, "Low Shelf Gain"), (2, "Low Mid Gain"), (3, "Mid Gain"), (4, "High Mid Gain"), (5, "Mid 2 Gain"), (6, "High Shelf Gain")] {
            out.push((Target::EqGain(b), format!("Channel EQ ▸ {name}"), info(name, -24.0, 24.0, 0.0, lg_dsp::Unit::Db, eq.bands[b].gain)));
        }
        if app.project.as_ref().and_then(|p| p.tracks.get(t)).is_some_and(|tr| tr.kind != lg_core::TrackKind::Audio) {
            let cur = app.artic.live.get(&t).and_then(|s| s.current).unwrap_or(0) as f32;
            out.push((Target::Articulation, "Non-automatable ▸ Main ▸ Articulation ID".into(), info("Articulation ID", 0.0, artic_max(app, t), 0.0, lg_dsp::Unit::None, cur)));
        }
        let inst = app.instrument_for(t).map(|n| crate::soundlib::plugin_of(&n).to_string()).unwrap_or_default();
        if let Some((params, values)) = app.engine.lock().ok().and_then(|e| e.instrument_params(t)) {
            for (p, val) in params.into_iter().zip(values) {
                out.push((Target::Instrument(p.id), format!("{inst} ▸ {}", p.name), info(p.name, p.min, p.max, p.default, p.unit, val)));
            }
        }
    }
    for (k, name, params, values) in effect_list(app, v) {
        for (p, val) in params.into_iter().zip(values) {
            out.push((Target::Effect(k, p.id), format!("Audio FX {} {name} ▸ {}", k + 1, p.name), info(p.name, p.min, p.max, p.default, p.unit, val)));
        }
    }
    out
}

/// The highest articulation ID a track's set uses (32 without a set).
fn artic_max(app: &App, t: usize) -> f32 {
    app.artic.tracks.get(&t).map(|s| s.artics.iter().map(|a| a.id).max().unwrap_or(1)).unwrap_or(32).max(1) as f32
}

/// A new mapping of `t` for a control of `kind`: Articulation ID from 1 to the next ID (a
/// button switches between two) or to the highest used (a knob), as Logic sets the range.
fn mapping_for(all: &[(Target, String, ParamInfo)], t: Target, kind: Kind) -> Mapping {
    let mut m = Mapping::new(t);
    if t == Target::Articulation {
        if let Some(p) = param_of(all, t) {
            let span = (p.max - p.min).max(1.0);
            m.lo = (1.0 - p.min) / span;
            m.hi = if kind == Kind::Button { (2.0f32.min(p.max) - p.min) / span } else { 1.0 };
        }
    }
    m
}

fn param_of(all: &[(Target, String, ParamInfo)], t: Target) -> Option<&ParamInfo> {
    all.iter().find(|x| x.0 == t).map(|x| &x.2)
}

/// Sets a parameter (in its own units).
pub fn set_target(app: &mut App, v: View, target: Target, value: f32) {
    match (v, target) {
        (View::Track(t), Target::Volume) => {
            if let Some(tr) = app.project.as_mut().and_then(|p| p.tracks.get_mut(t)) {
                tr.volume_db = value;
            }
            app.sync_mix();
            app.dirty = true;
        }
        (View::Track(t), Target::Pan) => {
            if let Some(tr) = app.project.as_mut().and_then(|p| p.tracks.get_mut(t)) {
                tr.pan = value;
            }
            app.sync_mix();
            app.dirty = true;
        }
        (View::Track(t), Target::Send(k)) => {
            if let Some(s) = app.sends.get_mut(&t).and_then(|v| v.get_mut(k)) {
                s.level_db = value;
            }
            app.dirty = true;
            app.load_engine();
        }
        (View::Track(t), Target::EqGain(b)) => {
            let mut eq = app.eqs.get(&t).copied().unwrap_or_default();
            eq.bands[b].gain = value;
            eq.bands[b].on = true;
            app.eqs.insert(t, eq);
            if let Ok(mut e) = app.engine.lock() {
                if let Some(tr) = e.tracks.get_mut(t) {
                    tr.eq = Some(eq);
                }
            }
            app.dirty = true;
        }
        (View::Track(t), Target::Articulation) => {
            let id = value.round().clamp(0.0, 255.0) as u8;
            let mut sw = app.artic.live.get(&t).cloned().unwrap_or_default();
            sw.current = (id > 0).then_some(id);
            app.artic.live.insert(t, sw);
        }
        (View::Track(t), Target::Instrument(id)) => {
            if let Ok(mut e) = app.engine.lock() {
                e.set_instrument_param(t, id, value);
            }
            app.dirty = true;
        }
        (_, Target::Effect(k, id)) => {
            let s = v.strip();
            if let Ok(mut e) = app.engine.lock() {
                e.set_effect_param(crate::mixer::fx_strip(s), k, id, value);
            }
            crate::mixstate::edit_inserts(app, s, |list| {
                if let Some(u) = list.get_mut(k) {
                    let i = id as usize;
                    if u.params.len() <= i {
                        u.params.resize(i + 1, 0.0);
                    }
                    u.params[i] = value;
                }
            });
            app.dirty = true;
        }
        _ => {}
    }
}

/// The parameter keywords a layout looks for first, in its order.
fn wanted(layout: &str) -> &'static [&'static str] {
    match layout {
        "Keyboard" => &["drive", "tone", "bell", "tremolo", "chorus", "phaser", "vibrato", "reverb", "attack", "release", "drawbar", "click", "percussion"],
        "Synthesizer" => &["cutoff", "resonance", "drive", "env", "attack", "decay", "sustain", "release", "glide", "lfo", "detune", "chorus", "reverb", "delay"],
        "Drums" => &["kick", "snare", "hat", "tom", "cymbal", "overhead", "room", "tune", "decay", "comp"],
        "Orchestral" => &["attack", "release", "vibrato", "expression", "dynamics", "brightness", "room", "reverb"],
        "Guitar & Bass" => &["tone", "drive", "gain", "attack", "release", "pickup", "mute", "comp", "reverb"],
        _ => &["cutoff", "drive", "tone", "attack", "release", "reverb", "mix", "level"],
    }
}

/// Automatic Smart Controls' layout for the patches measured on the Mac (AUTO.txt): patch name,
/// layout. Other patches follow the name rules in `layout_for` (unconfirmed).
pub const AUTO_MEASURED: &[(&str, &str)] = &[
    ("Deluxe Classic", "Electric Piano 8"),
    ("Steinway Grand Piano", "Modern Black 10"),
    ("Animated Sparks", "Modern Synth 8"),
    ("Rhythm Organ", "Vintage B3 Organ"),
    ("Solaris", "Modern Synth 2 Tab"),
    ("Echo Chords", "Modern Synth 12"),
    ("Cheap Organ", "Vintage Synth 6"),
    ("Mellotron Violins", "Mellotron"),
    ("Pawn Shop Percussion+", "Modern Black 2 Tab"),
    ("Classic Rock Organ", "Vintage B3 Organ"),
];

/// The layout Automatic Smart Controls picks for a patch (by its plug-in and category): Logic's
/// layout names. Measured so far: Deluxe Classic → Electric Piano 8 (the Mac, 2026-11-23); the
/// rest follow the names until the Mac's AUTO.txt lists Automatic's picks.
pub fn layout_for(app: &App, v: View) -> usize {
    let idx = |n: &str| LAYOUTS.iter().position(|l| l.0 == n).unwrap_or(0);
    let t = match v {
        View::Track(t) => t,
        View::Master => return idx("Master Channel"),
        // (Logic's aux panel with ChromaVerb is "Aux Channel Default": its two frames of five
        // knobs and a switch, measured; unconfirmed until AUTO.txt)
        View::Aux(_) => return idx("Aux Channel Default"),
    };
    let Some(tr) = app.project.as_ref().and_then(|p| p.tracks.get(t)) else { return idx("Generic Black 8") };
    if tr.kind == lg_core::TrackKind::Audio {
        return idx("General Audio 8");
    }
    if tr.kind == lg_core::TrackKind::Drummer {
        return idx("Acoustic Drums");
    }
    let name = app.instrument_for(t).unwrap_or_default().to_lowercase();
    let cat = crate::browser::patches().iter().find(|p| p.2.eq_ignore_ascii_case(&name)).map(|p| p.0.clone()).unwrap_or_default();
    let has = |w: &[&str]| w.iter().any(|x| name.contains(x));
    // Logic 13's picks measured on the Mac (AUTO.txt, 2026-11-24): by patch name first
    if let Some((_, l)) = AUTO_MEASURED.iter().find(|(p, _)| p.eq_ignore_ascii_case(&name)) {
        return idx(l);
    }
    idx(if has(&["808", "909", "electronic", "drum machine", "beat"]) {
        "Electronic Drums 10"
    } else if cat == "Drums & Percussion" || has(&["drum", "kit"]) {
        "Acoustic Drums"
    } else if has(&["organ", "b3", "tonewheel"]) {
        "Vintage B3 Organ"
    } else if has(&["clav"]) {
        "Vintage Clav"
    } else if has(&["mellotron"]) {
        "Mellotron"
    } else if has(&["harpsichord"]) {
        "Harpsichord"
    } else if has(&["grand", "steinway", "piano"]) && !has(&["electric", "e-piano"]) {
        // (Steinway Grand Piano -> Modern Black 10, measured)
        "Modern Black 10"
    } else if cat == "Keyboard" || has(&["electric piano", "e-piano", "suitcase", "wurli", "deluxe", "rhodes", "ep"]) {
        "Electric Piano 8"
    } else if has(&["string"]) {
        "Strings"
    } else if has(&["brass", "horn"]) {
        "Brass"
    } else if cat == "Brass & Woodwind" || has(&["flute", "sax", "clarinet", "oboe"]) {
        "Woodwind"
    } else if has(&["choir", "voice"]) {
        "Choir"
    } else if cat == "Bass" || has(&["bass"]) {
        "Electric Bass"
    } else if cat == "Guitar" || has(&["guitar"]) {
        "Electric Guitar"
    } else if has(&["retro", "vintage", "analog"]) {
        "Vintage Synth 8"
    } else if cat == "Synthesizer" || has(&["synth", "alchem", "pad", "lead", "sculpt", "es2", "trio", "poly"]) {
        "Modern Synth 8"
    } else {
        "Generic Black 8"
    })
}

/// A view's default screen controls for a layout: the patch's main parameters (by the
/// layout's keywords, then in order), switches on the buttons; the channel's own controls when
/// the sound has no plug-in parameters (a SoundFont sound).
pub fn default_controls(app: &App, v: View, layout: usize) -> Vec<Control> {
    let (full, mut knobs, buttons) = LAYOUTS.get(layout).copied().unwrap_or(LAYOUTS[0]);
    let lname = layout_kind(full);
    let all = parameters(app, v);
    let plug: Vec<&(Target, String, ParamInfo)> = all.iter().filter(|x| matches!(x.0, Target::Instrument(_) | Target::Effect(..))).collect();
    let mut used: Vec<Target> = Vec::new();
    let mut knob_list: Vec<Control> = Vec::new();
    let mut button_list: Vec<Control> = Vec::new();
    let is_switch = |i: &ParamInfo| i.unit == lg_dsp::Unit::OnOff;
    let is_knob = |i: &ParamInfo| !matches!(i.unit, lg_dsp::Unit::OnOff | lg_dsp::Unit::Menu);
    let push = |list: &mut Vec<Control>, used: &mut Vec<Target>, x: &(Target, String, ParamInfo), kind: Kind| {
        used.push(x.0);
        list.push(Control { label: x.2.name.clone(), kind, maps: vec![Mapping::new(x.0)], cc: None });
    };
    if plug.is_empty() && matches!(v, View::Track(_)) {
        for t in [Target::Volume, Target::Pan, Target::EqGain(1), Target::EqGain(3), Target::EqGain(6), Target::Send(0), Target::Send(1)] {
            if let Some(x) = all.iter().find(|x| x.0 == t) {
                if knob_list.len() < knobs {
                    push(&mut knob_list, &mut used, x, Kind::Knob);
                }
            }
        }
        for c in knob_list.iter_mut() {
            c.label = c.label.replace(" Shelf Gain", "").replace(" Gain", "");
        }
    } else {
        // an organ: its nine upper drawbars first (the Keyboard panel shows them as drawbars)
        let bars: Vec<&&(Target, String, ParamInfo)> = plug.iter().filter(|x| x.2.name.starts_with("Drawbar") && is_knob(&x.2)).take(9).collect();
        if lname == "Keyboard" && bars.len() == 9 {
            knobs += 9;
            for x in bars {
                push(&mut knob_list, &mut used, x, Kind::Knob);
            }
        }
        // effect panels: the first two plug-ins share the panel (five knobs and a switch each)
        let fx_of = |x: &(Target, String, ParamInfo)| if let Target::Effect(k, _) = x.0 { Some(k) } else { None };
        let mut fx: Vec<usize> = plug.iter().filter_map(|x| fx_of(x)).collect();
        fx.dedup();
        if matches!(lname, "Audio Effects" | "Master Effects") && fx.len() >= 2 {
            for &k in fx.iter().take(2) {
                let mine: Vec<&&(Target, String, ParamInfo)> = plug.iter().filter(|x| fx_of(x) == Some(k)).collect();
                let mut n = 0;
                for w in wanted(lname).iter().map(Some).chain(std::iter::repeat_n(None, 1)) {
                    let pick: Vec<&&(Target, String, ParamInfo)> = mine.iter().copied().filter(|x| is_knob(&x.2) && !used.contains(&x.0) && w.is_none_or(|w| x.2.name.to_lowercase().contains(w))).collect();
                    for x in pick {
                        if n < knobs / 2 && !used.contains(&x.0) {
                            push(&mut knob_list, &mut used, x, Kind::Knob);
                            n += 1;
                        }
                    }
                }
                if let Some(x) = mine.iter().copied().find(|x| is_switch(&x.2) && !used.contains(&x.0)) {
                    push(&mut button_list, &mut used, x, Kind::Button);
                }
            }
        }
        if let View::Track(t) = v {
            let plugin = app.instrument_for(t).map(|n| crate::soundlib::plugin_of(&n).to_string()).unwrap_or_default();
            for (label, name) in own_controls(&plugin) {
                if knob_list.len() >= knobs {
                    break;
                }
                if let Some(x) = plug.iter().find(|x| matches!(x.0, Target::Instrument(_)) && x.2.name == *name && !used.contains(&x.0)) {
                    push(&mut knob_list, &mut used, x, Kind::Knob);
                    if let Some(c) = knob_list.last_mut() {
                        c.label = label.to_string();
                    }
                }
            }
        }
        for w in wanted(lname) {
            if knob_list.len() >= knobs {
                break;
            }
            if let Some(x) = plug.iter().find(|x| is_knob(&x.2) && !used.contains(&x.0) && x.2.name.to_lowercase().contains(w)) {
                push(&mut knob_list, &mut used, x, Kind::Knob);
            }
        }
        for x in plug.iter() {
            if knob_list.len() >= knobs {
                break;
            }
            if is_knob(&x.2) && !used.contains(&x.0) {
                push(&mut knob_list, &mut used, x, Kind::Knob);
            }
        }
        for x in plug.iter() {
            if button_list.len() >= buttons {
                break;
            }
            if is_switch(&x.2) && !used.contains(&x.0) {
                push(&mut button_list, &mut used, x, Kind::Button);
            }
        }
    }
    while knob_list.len() < knobs {
        knob_list.push(Control { label: String::new(), kind: Kind::Knob, maps: Vec::new(), cc: None });
    }
    while button_list.len() < buttons {
        button_list.push(Control { label: String::new(), kind: Kind::Button, maps: Vec::new(), cc: None });
    }
    knob_list.extend(button_list);
    knob_list
}

/// A screen control's target as Logic's Smart Controls mapping archive has it (lg-core
/// smartmap.rs); None: no Logic counterpart (Articulation ID, a plug-in Studio can't place).
/// Only Volume is checked against Logic (N67); the rest are UNTESTED (see SmartTarget).
fn logic_target(app: &App, t: usize, target: Target) -> Option<lg_core::smartmap::SmartTarget> {
    use lg_core::smartmap::{send, SmartTarget, PAN};
    let tr = app.project.as_ref()?.tracks.get(t)?;
    // (a plug-in's Smart Controls slot: its AuCU slot - 2, the instrument 0)
    let slot = |u: &lg_core::plugin::Plugin| (u.slot >= 3).then(|| u.slot as u64 - 2);
    Some(match target {
        Target::Volume => SmartTarget::Volume,
        Target::Pan => SmartTarget::Channel(PAN),
        Target::Send(k) => SmartTarget::Channel(send(k as u64)),
        // (Channel EQ: 8 bands × on, frequency, gain, Q, as eq.rs reads Logic's)
        Target::EqGain(b) => SmartTarget::PlugIn { slot: slot(tr.plugins.iter().find(|u| u.name == "Channel EQ")?)?, param: 4 * b as u64 + 2 },
        Target::Instrument(id) => SmartTarget::PlugIn { slot: 0, param: id as u64 },
        Target::Effect(k, id) => SmartTarget::PlugIn { slot: slot(crate::mixstate::inserts(app, t).get(k)?)?, param: id as u64 },
        Target::Articulation => return None,
    })
}

/// The Smart Knobs re-mapped here, for the save: per track, (knob index, Logic target) of each
/// knob whose first mapping isn't the one its screen was made with; and the knobs that can't be
/// given a Logic target (their tracks' names).
pub fn remapped(app: &App) -> (Vec<(usize, Vec<(u64, lg_core::smartmap::SmartTarget)>)>, Vec<String>) {
    let mut out = Vec::new();
    let mut left = Vec::new();
    for (v, s) in &app.sc.screens {
        let View::Track(t) = *v else { continue };
        let made = default_controls(app, *v, s.layout);
        let mut list = Vec::new();
        let knobs = s.controls.iter().filter(|c| c.kind == Kind::Knob);
        let made_knobs: Vec<&Control> = made.iter().filter(|c| c.kind == Kind::Knob).collect();
        for (k, c) in knobs.enumerate() {
            let now = c.maps.first().map(|m| m.target);
            if now == made_knobs.get(k).and_then(|m| m.maps.first()).map(|m| m.target) {
                continue;
            }
            match now.and_then(|x| logic_target(app, t, x)) {
                Some(x) => list.push((k as u64, x)),
                None => left.push(app.project.as_ref().and_then(|p| p.tracks.get(t)).map_or_else(String::new, |tr| tr.name.clone())),
            }
        }
        if !list.is_empty() {
            out.push((t, list));
        }
    }
    (out, left)
}

/// The view's screen (made with the patch's layout the first time it's shown).
pub fn screen(app: &mut App, v: View) -> Screen {
    let sound = sound_of(app, v);
    if let Some(s) = app.sc.screens.get_mut(&v) {
        if s.sound.is_empty() {
            s.sound = sound.clone();
        }
        if s.sound == sound {
            return s.clone();
        }
    }
    let layout = layout_for(app, v);
    let s = Screen { layout, controls: default_controls(app, v, layout), sound, ..Default::default() };
    app.sc.screens.insert(v, s.clone());
    s
}

/// What a view's screen was made for: the track's sound and its parameter count (empty for
/// the master and auxes, whose screens stay).
fn sound_of(app: &App, v: View) -> String {
    let View::Track(t) = v else { return String::new() };
    let n = app.engine.lock().ok().and_then(|e| e.instrument_params(t)).map_or(0, |p| p.0.len());
    format!("{}#{n}", app.instrument_for(t).unwrap_or_default())
}

/// Studio's own instruments' screen controls, by parameter name (label, parameter): the
/// instruments without a list get their first parameters.
fn own_controls(plugin: &str) -> &'static [(&'static str, &'static str)] {
    let is = |n: &str| plugin == n || plugin.starts_with(&format!("{n} "));
    if is("Meow") {
        &[("Meow", "Filter EnvMod"), ("Attack", "Meow Attack"), ("Decay", "Meow Decay"), ("Release", "Meow Release"), ("Vibrato", "Vibrato Amount"), ("Chorus", "Chorus"), ("Noise", "Noise"), ("Master", "Master Volume")]
    } else if is("Monk") {
        &[("Vowel X", "Vowel"), ("Vowel Y", "Voice"), ("Glide", "Glide"), ("Vibrato", "Vibrato"), ("Voices", "Voices"), ("Breath", "Breath"), ("Reverb", "Reverb"), ("Volume", "Volume")]
    } else {
        &[]
    }
}

/// A control's value (0..1) from its first mapping's parameter.
pub fn control_value(c: &Control, all: &[(Target, String, ParamInfo)]) -> Option<f32> {
    let m = c.maps.first()?;
    let i = param_of(all, m.target)?;
    let share = if i.max > i.min { (i.value - i.min) / (i.max - i.min) } else { 0.0 };
    Some(m.control_value(share))
}

/// Moves a control: every mapping's parameter follows within its range.
pub fn move_control(app: &mut App, v: View, ci: usize, value: f32) {
    // (the main track's controls shown from a subtrack: adjusting focuses the main track)
    crate::scmain::adjusted(app, v);
    let s = screen(app, v);
    let Some(c) = s.controls.get(ci) else { return };
    let all = parameters(app, v);
    // Compare: the first edit keeps the values as they were
    if !s.comparing && s.saved.is_none() {
        let snap = snapshot(&s, &all);
        if let Some(sc) = app.sc.screens.get_mut(&v) {
            sc.saved = Some(snap);
        }
    }
    for m in c.maps.clone() {
        let Some(i) = param_of(&all, m.target).cloned() else { continue };
        let mut x = i.min + m.param_share(value) * (i.max - i.min);
        if i.unit == lg_dsp::Unit::OnOff {
            x = if x >= (i.min + i.max) / 2.0 { i.max } else { i.min };
        }
        set_target(app, v, m.target, x);
    }
    crate::autoext::screen_control_moved(app, v, ci, value);
}

fn snapshot(s: &Screen, all: &[(Target, String, ParamInfo)]) -> Vec<(Target, f32)> {
    let mut v: Vec<(Target, f32)> = Vec::new();
    for c in &s.controls {
        for m in &c.maps {
            if let Some(i) = param_of(all, m.target) {
                if !v.iter().any(|x| x.0 == m.target) {
                    v.push((m.target, i.value));
                }
            }
        }
    }
    v
}

/// Compare: shows the saved values (the edits kept), or goes back to the edits.
pub fn compare(app: &mut App, v: View) {
    let s = screen(app, v);
    let all = parameters(app, v);
    let (apply, next) = if s.comparing {
        (s.edited.clone(), Screen { comparing: false, edited: None, ..s.clone() })
    } else {
        let Some(saved) = s.saved.clone() else {
            app.tell("Nothing to compare: no edits since the settings were loaded");
            return;
        };
        (Some(saved), Screen { comparing: true, edited: Some(snapshot(&s, &all)), ..s.clone() })
    };
    app.sc.screens.insert(v, next);
    for (t, val) in apply.unwrap_or_default() {
        set_target(app, v, t, val);
    }
}

/// The routing destinations of the selected track: the track, then each aux it sends to.
fn destinations(app: &App) -> Vec<Option<usize>> {
    let mut v = vec![None];
    if let Some(t) = app.selected_track {
        for s in app.sends.get(&t).into_iter().flatten() {
            if let Some(k) = app.auxes.iter().position(|a| a.bus == s.bus) {
                if !v.contains(&Some(k)) {
                    v.push(Some(k));
                }
            }
        }
    }
    v
}

/// Smart Controls' key commands.
pub fn command(app: &mut App, name: &str) -> bool {
    match name {
        "Show Smart Controls" => {
            app.bottom = if app.bottom == crate::app::Bottom::SmartControls { crate::app::Bottom::None } else { crate::app::Bottom::SmartControls };
        }
        "Open Smart Controls" | "Open Smart Controls…" => app.sc.window = true,
        "Toggle Track Master View" => {
            app.sc.master = !app.sc.master;
            app.sc.selected = 0;
        }
        "Cycle Through Routing Destination Views" => {
            app.sc.master = false;
            let d = destinations(app);
            let i = d.iter().position(|x| *x == app.sc.dest).unwrap_or(0);
            app.sc.dest = d[(i + 1) % d.len()];
            app.sc.selected = 0;
            if d.len() == 1 {
                app.tell("The track sends to no aux");
            }
        }
        "Cycle Through Subviews" => {
            let Some(v) = view(app) else { return true };
            screen(app, v);
            let n = pages(app, v);
            if let Some(s) = app.sc.screens.get_mut(&v) {
                s.subview = (s.subview + 1) % n.max(1);
            }
        }
        "Add Mapping" => {
            let Some(v) = view(app) else { return true };
            screen(app, v);
            let sel = app.sc.selected;
            app.sc.inspector = true;
            learn(app, v, sel);
            app.tell("Add Mapping: move the parameter to add, or choose it in the Smart Controls inspector");
        }
        "Learn Parameter Mapping" => {
            let Some(v) = view(app) else { return true };
            let sel = app.sc.selected;
            if app.sc.learn.is_some() {
                app.sc.learn = None;
            } else {
                learn(app, v, sel);
            }
        }
        "Learn External Assignment" => {
            let Some(v) = view(app) else { return true };
            app.sc.learn_cc = if app.sc.learn_cc.is_some() { None } else { Some((v, app.sc.selected)) };
            if app.sc.learn_cc.is_some() {
                app.tell("Move a control on your MIDI controller to assign it");
            }
        }
        "Map all Controls" | "Map all Unmapped Controls" | "Automatic Smart Controls" => {
            let Some(v) = view(app) else { return true };
            let mut s = screen(app, v);
            if name == "Automatic Smart Controls" {
                s.layout = layout_for(app, v);
            }
            let fresh = default_controls(app, v, s.layout);
            if name == "Automatic Smart Controls" {
                s.controls = fresh;
            } else {
                for (c, f) in s.controls.iter_mut().zip(fresh) {
                    if name == "Map all Controls" || c.maps.is_empty() {
                        c.maps = f.maps;
                        if c.label.is_empty() || name == "Map all Controls" {
                            c.label = f.label;
                        }
                    }
                }
            }
            app.sc.screens.insert(v, s);
            app.dirty = true;
        }
        "Copy Mapping" | "Copy All Mappings" | "Paste Mapping" | "Paste Mappings" | "Delete Mapping" => {
            let Some(v) = view(app) else { return true };
            let mut s = screen(app, v);
            let sel = app.sc.selected;
            let Some(c) = s.controls.get_mut(sel) else { return true };
            match name {
                "Copy Mapping" => app.sc.map_clip = c.maps.first().map(|m| vec![*m]),
                "Copy All Mappings" => app.sc.map_clip = Some(c.maps.clone()),
                "Paste Mapping" => {
                    if let Some(m) = app.sc.map_clip.as_ref().and_then(|x| x.first()).copied() {
                        if c.maps.is_empty() {
                            c.maps.push(m);
                        } else {
                            c.maps[0] = m;
                        }
                    }
                }
                "Paste Mappings" => {
                    if let Some(ms) = app.sc.map_clip.clone() {
                        c.maps = ms;
                    }
                }
                _ => {
                    if !c.maps.is_empty() {
                        c.maps.remove(0);
                    }
                }
            }
            app.sc.screens.insert(v, s);
            app.dirty = true;
        }
        "Toggle Channel Strip Arpeggiator" => {
            let Some(t) = app.selected_track else { return true };
            // (the Arpeggiator MIDI plug-in in the strip's MIDI FX slots: scarp.rs)
            let on = crate::scarp::toggle(app, t);
            app.tell(if on { "Arpeggiator on" } else { "Arpeggiator off" });
        }
        _ => return false,
    }
    true
}

fn learn(app: &mut App, v: View, ci: usize) {
    let snap: Vec<(Target, f32)> = parameters(app, v).into_iter().map(|x| (x.0, x.2.value)).collect();
    app.sc.learn = Some((v, ci, snap));
}

/// Each frame: Learn watches for the first parameter that moves (in a plug-in window, the
/// channel strip or the Mixer) and maps it to the control.
pub fn update(app: &mut App) {
    let Some((v, ci, snap)) = app.sc.learn.clone() else { return };
    let now = parameters(app, v);
    if now.len() != snap.len() {
        learn(app, v, ci);
        return;
    }
    let moved = now.iter().find(|x| snap.iter().find(|s| s.0 == x.0).is_some_and(|s| (s.1 - x.2.value).abs() > 1e-5 * (x.2.max - x.2.min).abs().max(1e-3)));
    if let Some((t, path, info)) = moved.cloned() {
        screen(app, v);
        if let Some(c) = app.sc.screens.get_mut(&v).and_then(|s| s.controls.get_mut(ci)) {
            if !c.maps.iter().any(|m| m.target == t) {
                c.maps.push(Mapping::new(t));
            }
            if c.label.is_empty() {
                c.label = info.name.clone();
            }
        }
        app.sc.learn = None;
        app.tell(format!("Mapped to {path}"));
    }
}

/// A MIDI controller moved: assigned during Learn External Assignment; afterwards it drives
/// the screen controls it's assigned to (and isn't passed on to the instrument). True when used.
pub fn midi_cc(app: &mut App, cc: u8, value: u8) -> bool {
    if let Some((v, _)) = app.sc.learn_cc {
        // (learning goes on: select another control and move another hardware control to
        // assign that too; Learn again ends it)
        let ci = app.sc.selected;
        app.sc.learn_cc = Some((v, ci));
        screen(app, v);
        if let Some(s) = app.sc.screens.get_mut(&v) {
            for c in s.controls.iter_mut() {
                if c.cc == Some(cc) {
                    c.cc = None;
                }
            }
            if let Some(c) = s.controls.get_mut(ci) {
                c.cc = Some(cc);
            }
        }
        app.tell(format!("Assigned controller {cc}"));
        return true;
    }
    let Some(v) = view(app) else { return false };
    let Some(s) = app.sc.screens.get(&v) else { return false };
    let hits: Vec<usize> = s.controls.iter().enumerate().filter(|(_, c)| c.cc == Some(cc)).map(|(i, _)| i).collect();
    for &i in &hits {
        move_control(app, v, i, value as f32 / 127.0);
    }
    !hits.is_empty()
}

fn page_params(app: &App, v: View) -> Vec<(Target, String, ParamInfo)> {
    parameters(app, v).into_iter().filter(|x| matches!(x.0, Target::Instrument(_) | Target::Effect(..)) && !matches!(x.2.unit, lg_dsp::Unit::Menu)).collect()
}

/// How many subviews the view has: the layout's page, then pages of the plug-in parameters
/// it doesn't show.
fn pages(app: &App, v: View) -> usize {
    let Some(s) = app.sc.screens.get(&v) else { return 1 };
    let per = s.controls.len().max(1);
    1 + page_params(app, v).len().saturating_sub(per).div_ceil(per)
}

/// A subview's controls: page 0 is the layout's own; later pages the next parameters.
fn page_controls(app: &App, v: View, s: &Screen) -> Vec<Control> {
    if s.subview == 0 {
        return s.controls.clone();
    }
    let per = s.controls.len().max(1);
    page_params(app, v).iter().skip(s.subview * per).take(per).map(|x| Control { label: x.2.name.clone(), kind: if x.2.unit == lg_dsp::Unit::OnOff { Kind::Button } else { Kind::Knob }, maps: vec![Mapping::new(x.0)], cc: None }).collect()
}

fn format_value(v: f32, unit: lg_dsp::Unit) -> String {
    use lg_dsp::Unit::*;
    match unit {
        Db => format!("{v:.1} dB"),
        Hz => if v >= 1000.0 { format!("{:.2} kHz", v / 1000.0) } else { format!("{v:.0} Hz") },
        Ms => format!("{v:.0} ms"),
        Seconds => format!("{v:.2} s"),
        Percent => format!("{v:.0} %"),
        Ratio => format!("{v:.1} : 1"),
        Semitones => format!("{v:+.0} st"),
        Cents => format!("{v:+.0} ct"),
        Octaves => format!("{v:.2} oct"),
        Pan => format!("{:+.0}", v * 64.0),
        OnOff => if v >= 0.5 { "On".into() } else { "Off".into() },
        _ => format!("{v:.2}"),
    }
}

fn header_button(ui: &mut egui::Ui, r: Rect, id: &str, label: &str, on: bool, tip: &str) -> egui::Response {
    let resp = ui.interact(r, ui.scope_id().with(("sch", id)), Sense::click()).on_hover_text(tip);
    let p = ui.painter();
    p.rect_filled(r, 5.0, if on { look::accent() } else if resp.hovered() { look::button_on() } else { look::group_bg() });
    if label.chars().count() == 1 && !label.is_ascii() {
        crate::glyphs::paint(p, r, label, 14.0, if on { Color32::WHITE } else { look::text() });
    } else {
        p.text(r.center(), Align2::CENTER_CENTER, label, look::regular(12.0), if on { Color32::WHITE } else { look::text() });
    }
    resp
}

/// The header's colours: Logic 13's dark ones (measured), the look's in light mode.
struct Hc {
    bar: Color32,
    button: Color32,
    button_off: Color32,
    lit: Color32,
    text: Color32,
    text_off: Color32,
    divider: Color32,
}

impl Hc {
    fn now() -> Hc {
        let rgb = |c: u32| Color32::from_rgb((c >> 16) as u8, (c >> 8) as u8, c as u8);
        if kn_ui::theme::is_light() {
            Hc { bar: look::header_bg(), button: look::group_bg(), button_off: look::group_bg().gamma_multiply(0.9), lit: look::accent(), text: look::text(), text_off: look::text_dim(), divider: look::line() }
        } else {
            Hc { bar: rgb(0x262626), button: rgb(0x363636), button_off: rgb(0x2e2e2e), lit: rgb(0x0666af), text: rgb(0xe0e0e0), text_off: rgb(0x626262), divider: rgb(0x6a6a6a) }
        }
    }
}

/// The header controls' corner radius (measured 6.5 pt).
const HEAD_R: f32 = 6.5;

/// A joined segmented control of Logic's header: one rounded group, the chosen segment lit
/// (its outer corners rounded), segments of the measured widths; the segment clicked.
fn segmented_at(ui: &mut egui::Ui, p: &egui::Painter, hc: &Hc, r: Rect, id: &str, segs: &[(&str, f32)], on: usize, tips: &[&str]) -> Option<usize> {
    p.rect_filled(r, HEAD_R, hc.button);
    let mut hit = None;
    let mut x = r.min.x;
    let n = segs.len();
    for (k, (l, w)) in segs.iter().enumerate() {
        let sr = Rect::from_min_size(pos2(x, r.min.y), vec2(*w, r.height()));
        x += w;
        let resp = ui.interact(sr, ui.scope_id().with((id, k)), Sense::click()).on_hover_text(tips.get(k).copied().unwrap_or(""));
        if k == on {
            let rr = HEAD_R as u8 as f32;
            let (wst, est) = (if k == 0 { rr } else { 0.0 }, if k + 1 == n { rr } else { 0.0 });
            p.rect_filled(sr, egui::CornerRadius { nw: wst as u8, sw: wst as u8, ne: est as u8, se: est as u8 }, hc.lit);
        }
        p.with_clip_rect(sr).text(sr.center(), Align2::CENTER_CENTER, *l, look::regular(13.0), if k == on { Color32::WHITE } else { hc.text });
        if resp.clicked() {
            hit = Some(k);
        }
    }
    hit
}

/// Logic's up / down chevrons (7 × 3.5 pt each, 1.5 pt strokes, 7 pt apart).
fn up_down_chevrons(p: &egui::Painter, c: Pos2, col: Color32) {
    let st = Stroke::new(1.5, col);
    p.add(egui::Shape::line(vec![c + vec2(-3.5, -2.0), c + vec2(0.0, -5.5), c + vec2(3.5, -2.0)], st));
    p.add(egui::Shape::line(vec![c + vec2(-3.5, 2.0), c + vec2(0.0, 5.5), c + vec2(3.5, 2.0)], st));
}

/// A pop-up button's down chevron (7 × 3.5 pt).
fn down_chevron(p: &egui::Painter, c: Pos2, col: Color32) {
    p.add(egui::Shape::line(vec![c + vec2(-3.5, -1.75), c + vec2(0.0, 1.75), c + vec2(3.5, -1.75)], Stroke::new(1.5, col)));
}

/// The Smart Controls inspector button's icon (Logic's two switches, 11 × 12 pt; the icon
/// font's br::SC_INSPECTOR on its 24-point grid).
fn inspector_icon(p: &egui::Painter, c: Pos2, col: Color32) {
    crate::glyphs::paint(p, Rect::from_center_size(c, Vec2::splat(24.0)), crate::glyphs::br::SC_INSPECTOR, 24.0, col);
}

/// The Arpeggiator button's icon (Logic's five dots, 14 × 11 pt: br::ARPEGGIATOR).
fn arp_icon(p: &egui::Painter, c: Pos2, col: Color32) {
    crate::glyphs::paint(p, Rect::from_center_size(c + vec2(-0.5, -1.0), Vec2::splat(24.0)), crate::glyphs::br::ARPEGGIATOR, 24.0, col);
}

/// Keys while Smart Controls have the key focus (clicked last): the Smart Controls group.
pub fn key_press(app: &mut App, key: egui::Key, m: egui::Modifiers) -> bool {
    let over = crate::focus::clicked_in(app, app.sc.rect) && (app.sc.window || app.bottom == crate::app::Bottom::SmartControls);
    if !over {
        return false;
    }
    for b in crate::keymap::bindings().iter().filter(|b| b.area == "Smart Controls") {
        if b.key == key && b.cmd == m.command && b.alt == m.alt && b.shift == m.shift {
            let c = b.command.clone();
            return command(app, &c);
        }
    }
    false
}

pub fn show(app: &mut App, ui: &mut egui::Ui, area: Rect) {
    app.sc.rect = Some(area);
    update(app);
    let p = ui.painter_at(area);
    p.rect_filled(area, 0.0, look::pane_bg());
    p.hline(area.x_range(), area.min.y, Stroke::new(1.0, look::line()));
    if crate::trackbasics::folder_main_selected(app) {
        p.text(area.center(), Align2::CENTER_CENTER, "A folder stack's main track has no Smart Controls", look::regular(13.0), look::text_dim());
        return;
    }
    crate::sceq::env_pre(app);
    let Some(v) = view(app) else {
        p.text(area.center(), Align2::CENTER_CENTER, "Select a track to see its Smart Controls", look::regular(13.0), look::text_dim());
        return;
    };
    crate::sceq::env_hook(app, v);
    let s = screen(app, v);
    // ---- the header, as Logic's: the inspector button, Track | Master (or the aux) with the
    // Master Effects pop-up, Compare; Controls | EQ in the middle; the patch's own buttons at the
    // right (Tuner, Remix FX, Keyswitches, the subview, the Arpeggiator)
    let head = Rect::from_min_size(area.min, vec2(area.width(), crate::app::SC_HEAD_H));
    // (Logic 13's header, measured from the Mac's header-*.png: the bar #262626, controls 23 pt
    // high at y 8.5, 6.5 pt corners, #363636 buttons, the lit segment #0666AF, 13 pt type #E0E0E0;
    // x from the pane's left edge as captured)
    let hc = Hc::now();
    p.rect_filled(head, 0.0, hc.bar);
    let b = |x: f32, w: f32| Rect::from_min_size(pos2(head.min.x + x, head.min.y + 8.5), vec2(w, 23.0));
    let ir = b(10.0, 35.0);
    let iresp = ui.interact(ir, ui.scope_id().with(("sch", "insp")), Sense::click()).on_hover_text("Smart Controls Inspector");
    p.rect_filled(ir, HEAD_R, if app.sc.inspector { hc.lit } else { hc.button });
    inspector_icon(&p, ir.center(), if app.sc.inspector { Color32::WHITE } else { hc.text });
    if iresp.clicked() {
        app.sc.inspector = !app.sc.inspector;
    }
    let dests = destinations(app);
    let second = match (app.sc.master, app.sc.dest.and_then(|d| app.auxes.get(d))) {
        (false, Some(a)) => a.name.clone(),
        _ => "Master".to_string(),
    };
    let away = app.sc.master || matches!(v, View::Aux(_));
    // Track | Master (55…239) and the Master Effects pop-up's chevrons (239…265), one group
    let seg = b(55.0, 210.0);
    match segmented_at(ui, &p, &hc, seg, "sc-src", &[("Track", 91.5), (second.as_str(), 92.5)], usize::from(away), &["Show the track's Smart Controls", "Show the Smart Controls for the master effects (or the aux chosen)"]) {
        Some(0) if away => {
            app.sc.master = false;
            app.sc.dest = None;
        }
        Some(1) if !away => {
            command(app, "Toggle Track Master View");
        }
        _ => {}
    }
    // the Master Effects pop-up (the chevrons): Master and the auxes the track sends to
    let dr = Rect::from_min_max(pos2(seg.min.x + 184.0, seg.min.y), seg.max);
    let dresp = ui.interact(dr, ui.scope_id().with("sc-dest"), Sense::click()).on_hover_text("Master Effects: the master or an aux the track sends to");
    p.vline(dr.min.x + 0.25, (seg.min.y + 4.0)..=(seg.min.y + 17.5), Stroke::new(1.0, hc.divider));
    up_down_chevrons(&p, pos2(dr.min.x + 12.5, seg.center().y), hc.text);
    egui::Popup::menu(&dresp).show_fit(|ui| {
        if ui.add(egui::Button::selectable(app.sc.master, "Master")).clicked() {
            app.sc.master = true;
            app.sc.dest = None;
            ui.close();
        }
        for d in dests.iter().flatten() {
            let n = app.auxes.get(*d).map(|a| a.name.clone()).unwrap_or_default();
            if ui.add(egui::Button::selectable(!app.sc.master && app.sc.dest == Some(*d), n)).clicked() {
                app.sc.master = false;
                app.sc.dest = Some(*d);
                app.sc.selected = 0;
                ui.close();
            }
        }
    });
    let can_compare = s.saved.is_some() || s.comparing;
    let cr = b(274.0, 75.0);
    let cresp = ui.interact(cr, ui.scope_id().with(("sch", "compare")), Sense::click()).on_hover_text("Compare the edits with the saved settings");
    p.rect_filled(cr, HEAD_R, if s.comparing { hc.lit } else if can_compare { hc.button } else { hc.button_off });
    p.text(cr.center(), Align2::CENTER_CENTER, "Compare", look::regular(13.0), if s.comparing { Color32::WHITE } else if can_compare { hc.text } else { hc.text_off });
    if cresp.clicked() && can_compare {
        compare(app, v);
    }
    // Controls | EQ, centred in the pane (480…667 of 1148; clear of the left-hand group)
    let cx = (head.center().x - 0.5).max(cr.max.x + 10.0 + 93.5);
    let ce = Rect::from_min_size(pos2(cx - 93.5, head.min.y + 8.5), vec2(187.0, 23.0));
    if let Some(k) = segmented_at(ui, &p, &hc, ce, "sc-tab", &[("Controls", 92.0), ("EQ", 95.0)], usize::from(app.sc.eq_view), &["Show the screen controls", "Show the Channel EQ"]) {
        app.sc.eq_view = k == 1;
    }
    if app.sc.eq_view {
        p.hline(head.x_range(), head.max.y, Stroke::new(1.0, look::line()));
        crate::sceq::show(app, ui, Rect::from_min_max(pos2(area.min.x, head.max.y + 1.0), area.max), v);
        return;
    }
    // at the right, from the edge in (10 pt margin)
    let b = |x: f32, w: f32| Rect::from_min_size(pos2(x, head.min.y + 8.5), vec2(w, 23.0));
    let mut rx = head.max.x - 10.0;
    // the Arpeggiator, as Logic's: an icon button (35 pt; lit #0666AF while on); while it's on,
    // its 200 pt preset pop-up appears 8 pt to its left (Note Order, Rate, Octave Range, Open
    // Arpeggiator…)
    if let View::Track(t) = v {
        let on = crate::scarp::is_on(app, t);
        let ab = b(rx - 35.0, 35.0);
        let aresp = ui.interact(ab, ui.scope_id().with(("sch", "arp")), Sense::click()).on_hover_text("Arpeggiator: turn it on or off");
        p.rect_filled(ab, HEAD_R, if on { hc.lit } else { hc.button });
        arp_icon(&p, ab.center(), if on { Color32::WHITE } else { hc.text });
        if aresp.clicked() {
            command(app, "Toggle Channel Strip Arpeggiator");
        }
        rx = ab.min.x - 8.0;
        if on {
            // (200 pt, measured; narrower when the pane leaves less room right of Controls | EQ)
            let w = (rx - (ce.max.x + 10.0)).clamp(90.0, 200.0);
            let pr = b(rx - w, w);
            let presp = ui.interact(pr, ui.scope_id().with("arp-menu"), Sense::click()).on_hover_text("Arpeggiator settings");
            p.rect_filled(pr, HEAD_R, hc.button);
            p.with_clip_rect(pr.shrink2(vec2(15.0, 0.0))).text(pos2(pr.min.x + 15.0, pr.center().y), Align2::LEFT_CENTER, "Default Preset", look::regular(13.0), hc.text);
            down_chevron(&p, pos2(pr.max.x - 13.5, pr.center().y + 0.25), hc.text);
            egui::Popup::menu(&presp).show_fit(|ui| crate::scarp::menu(app, ui, t));
            rx = pr.min.x - 8.0;
        }
    }
    let b = |x: f32, w: f32| Rect::from_min_size(pos2(x, head.center().y - 11.5), vec2(w, 23.0));
    // (Logic 13's header has no subview button: Cycle Through Subviews is its key command only)
    // audio tracks: the Tuner button
    if let View::Track(t) = v
        && app.project.as_ref().and_then(|p| p.tracks.get(t)).is_some_and(|tr| tr.kind == lg_core::TrackKind::Audio)
    {
        if header_button(ui, b(rx - 54.0, 54.0), "tuner", "Tuner", app.show_tuner, "Open the Tuner").clicked() {
            app.show_tuner = !app.show_tuner;
        }
        rx -= 62.0;
    }
    // a strip with a Remix FX: its Remix FX button opens the plug-in window
    if let Some(k) = crate::mixstate::inserts(app, v.strip()).iter().position(|u| u.name == "Remix FX") {
        let open = app.mix.fx_window == Some((v.strip(), k));
        if header_button(ui, b(rx - 74.0, 74.0), "remixfx", "Remix FX", open, "Open the Remix FX window").clicked() {
            app.mix.fx_window = if open { None } else { Some((v.strip(), k)) };
        }
        rx -= 82.0;
    }
    // a track with an Articulation Set: the Keyswitches button (artic.rs)
    if let View::Track(t) = v
        && app.artic.tracks.contains_key(&t)
    {
        let on = app.artic.keys_view;
        if header_button(ui, b(rx - 92.0, 92.0), "keys", "Keyswitches", on, "Show the Keyswitches view").clicked() {
            app.artic.keys_view = !on;
        }
        if app.artic.keys_view {
            crate::artic::keyswitch_view(app, ui, Rect::from_min_max(pos2(area.min.x, head.max.y), area.max), t);
            return;
        }
    }
    p.hline(head.x_range(), head.max.y, Stroke::new(1.0, look::line()));
    let mut body = Rect::from_min_max(pos2(area.min.x, head.max.y + 1.0), area.max);
    if app.sc.inspector {
        let ir = Rect::from_min_max(body.min, pos2(body.min.x + 250.0, body.max.y));
        inspector(app, ui, ir, v);
        body.min.x = ir.max.x + 1.0;
    }
    // ---- Studio's own Monk and Meow: their plug-in panels (live), the mapping stays for the
    // inspector and MIDI
    let s = screen(app, v);
    if s.subview == 0
        && let View::Track(t) = v
        && let Some(k) = own_panel(app, t)
    {
        match k {
            crate::synthwin::Synth::Monk => crate::monkwin::panel_in(app, ui, body.shrink(6.0), t),
            _ => crate::meowwin::panel_in(app, ui, body.shrink(6.0), t),
        }
        return;
    }
    // ---- the screen controls: the layout's themed panel (scpanel.rs)
    let controls = page_controls(app, v, &s);
    let all = parameters(app, v);
    let pointer_down = ui.input(|i| i.pointer.any_down());
    let insp = app.sc.inspector;
    let slots = panel_slots(app, v, &controls);
    let panel = crate::scpanel::build(LAYOUTS[s.layout.min(LAYOUTS.len() - 1)].0, &slots);
    let info = |ci: usize| controls.get(ci).and_then(|c| c.maps.first().and_then(|m| param_of(&all, m.target).cloned().map(|i| (*m, i))));
    let value = |ci: usize| controls.get(ci).and_then(|c| control_value(c, &all));
    let default = |ci: usize| controls.get(ci).map_or(0.0, |c| control_value_default(c, &all));
    let label = |ci: usize| controls.get(ci).map(|c| c.label.clone()).unwrap_or_default();
    let shown = |ci: usize, x: f32| info(ci).map(|(m, i)| format_value(i.min + m.param_share(x) * (i.max - i.min), i.unit)).unwrap_or_default();
    let parse = |ci: usize, text: &str| {
        let (m, i) = info(ci)?;
        let n = crate::scknob::leading_number(text)?;
        (i.max > i.min).then(|| m.control_value(((n - i.min) / (i.max - i.min)).clamp(0.0, 1.0)))
    };
    let learning = app.sc.learn.as_ref().filter(|l| l.0 == v).map(|l| l.1).or(app.sc.learn_cc.filter(|l| l.0 == v).map(|l| l.1));
    let vals = crate::scpanel::Values { value: &value, default: &default, label: &label, shown: &shown, parse: &parse, selected: (insp && s.subview == 0).then_some(app.sc.selected), learning, show_unmapped: insp };
    let out = crate::scpanel::draw(ui, body, &panel, &vals, ui.scope_id().with(("sc", v, s.subview)));
    let mut moves = out.moves;
    if let Some(ci) = out.clicked
        && s.subview == 0
    {
        app.sc.selected = ci;
        // an unmapped control opens the inspector to map it
        if controls.get(ci).is_some_and(|c| c.maps.is_empty()) {
            app.sc.inspector = true;
        }
    }
    if let Some((ci, at)) = out.context {
        app.sc.ctx_menu = Some((v, ci, at));
    }
    moves.retain(|(ci, _)| controls.get(*ci).is_some_and(|c| !c.maps.is_empty()));
    if !moves.is_empty() {
        // a channel control's drag is one undo step (plug-in parameters stay out of the
        // project's undo, as in the plug-in windows)
        let channel = moves.iter().any(|(ci, _)| controls.get(*ci).is_some_and(|c| c.maps.iter().any(|m| matches!(m.target, Target::Volume | Target::Pan))));
        if channel && !app.sc.drag_step {
            app.checkpoint("Smart Control");
            app.sc.drag_step = true;
        }
        for (ci, x) in moves {
            if s.subview == 0 {
                move_control(app, v, ci, x);
            } else if let Some(c) = controls.get(ci) {
                for m in &c.maps {
                    if let Some(i) = param_of(&all, m.target) {
                        set_target(app, v, m.target, i.min + m.param_share(x) * (i.max - i.min));
                    }
                }
            }
        }
    }
    if !pointer_down {
        app.sc.drag_step = false;
    }
    if controls.iter().all(|c| c.maps.is_empty()) && controls.is_empty() {
        p.text(body.center(), Align2::CENTER_CENTER, if v == View::Master { "No master effects: add one to the Stereo Out to see its Smart Controls" } else { "No Smart Controls for this channel strip" }, look::regular(12.0), look::text_dim());
    }
}

/// The track's instrument when it's one with its own Smart Controls panel (Monk, Meow).
pub fn own_panel(app: &App, t: usize) -> Option<crate::synthwin::Synth> {
    use crate::synthwin::Synth;
    let e = app.engine.lock().ok()?;
    let ins = e.units.get(t)?.instrument.as_ref()?;
    crate::synthwin::kind_of(ins.as_any()?).filter(|k| matches!(k, Synth::Monk | Synth::Meow))
}

/// Each control's kind, label and the plug-in it maps (its panel section).
fn panel_slots(app: &App, v: View, controls: &[Control]) -> Vec<crate::scpanel::Slot> {
    let inserts = crate::mixstate::inserts(app, v.strip());
    let inst = match v {
        View::Track(t) => app.instrument_for(t).map(|n| crate::soundlib::plugin_of(&n).to_string()),
        _ => None,
    };
    controls.iter().map(|c| {
        let group = c.maps.first().and_then(|m| match m.target {
            Target::Effect(k, _) => inserts.get(k).map(|u| lg_fx::shown(&u.name).to_string()),
            Target::Instrument(_) => inst.clone(),
            _ => None,
        });
        let effect = c.maps.first().is_some_and(|m| matches!(m.target, Target::Effect(..)));
        crate::scpanel::Slot { kind: c.kind, label: c.label.clone(), group, effect }
    }).collect()
}

fn control_value_default(c: &Control, all: &[(Target, String, ParamInfo)]) -> f32 {
    c.maps.first().and_then(|m| param_of(all, m.target).map(|i| m.control_value(if i.max > i.min { (i.default - i.min) / (i.max - i.min) } else { 0.0 }))).unwrap_or(0.0)
}

/// The Arpeggiator's menu: Off, the note orders, Rate, Octave Range, Latch, Note Length,
/// Velocity. (Replaced by scarp::menu: the button now drives the Arpeggiator plug-in.)
#[allow(dead_code)]
fn arp_menu(app: &mut App, ui: &mut egui::Ui, t: usize) {
    let mut a = app.sc.arps.get(&t).copied().unwrap_or_default();
    let before = a;
    ui.set_min_width(200.0);
    if ui.add(egui::Button::selectable(!a.on, "Off")).clicked() {
        a.on = false;
    }
    ui.separator();
    ui.label(egui::RichText::new("Note Order").color(look::text_dim()));
    for o in arp::Order::ALL {
        if ui.add(egui::Button::selectable(a.on && a.order == o, o.name())).clicked() {
            a.order = o;
            a.on = true;
        }
    }
    ui.separator();
    ui.menu_button_fit(format!("Rate: {}", arp::RATES[a.rate.min(arp::RATES.len() - 1)].0), |ui| {
        for (k, (n, _)) in arp::RATES.iter().enumerate() {
            if ui.add(egui::Button::selectable(a.rate == k, *n)).clicked() {
                a.rate = k;
            }
        }
    });
    ui.menu_button_fit(format!("Octave Range: {}", a.octaves), |ui| {
        for o in 1..=4u8 {
            if ui.add(egui::Button::selectable(a.octaves == o, o.to_string())).clicked() {
                a.octaves = o;
            }
        }
    });
    ui.menu_button_fit(format!("Latch: {}", a.latch.name()), |ui| {
        for l in arp::Latch::ALL {
            if ui.add(egui::Button::selectable(a.latch == l, l.name())).clicked() {
                a.latch = l;
            }
        }
    });
    ui.horizontal(|ui| {
        ui.label("Note Length");
        let mut g = a.gate * 100.0;
        if ui.add(egui::DragValue::new(&mut g).range(5.0..=100.0).suffix(" %")).changed() {
            a.gate = g / 100.0;
        }
    });
    ui.horizontal(|ui| {
        let mut fixed = a.velocity.is_some();
        if ui.checkbox(&mut fixed, "Fixed Velocity").changed() {
            a.velocity = if fixed { Some(100) } else { None };
        }
        if let Some(v) = a.velocity.as_mut() {
            ui.add(egui::DragValue::new(v).range(1..=127));
        }
    });
    if a != before {
        app.sc.arps.insert(t, a);
        app.dirty = true;
        app.load_engine();
    }
}

/// The Smart Controls inspector: the layout, the selected control's name, its mappings (each
/// with its parameter and range), Add Mapping, Learn; the external assignment.
fn inspector(app: &mut App, ui: &mut egui::Ui, r: Rect, v: View) {
    let p = ui.painter_at(r);
    p.rect_filled(r, 0.0, look::header_bg());
    p.vline(r.max.x, r.y_range(), Stroke::new(1.0, look::line()));
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(r.shrink(8.0)).layout(egui::Layout::top_down(egui::Align::Min)));
    let ui = &mut child;
    let mut s = screen(app, v);
    let before = s.clone();
    let mut run: Option<&str> = None;
    let sel = app.sc.selected.min(s.controls.len().saturating_sub(1));
    let learning = app.sc.learn.as_ref().is_some_and(|l| l.0 == v && l.1 == sel);
    let learning_cc = app.sc.learn_cc.is_some_and(|l| l.0 == v && l.1 == sel);
    let all = parameters(app, v);
    let mut run_open: Option<Vec<Target>> = None;
    egui::ScrollArea::vertical().id_salt("sc-insp").auto_shrink([false, false]).show(ui, |ui| {
        ui.horizontal(|ui| {
            ui.label("Layout");
            egui::ComboBox::from_id_salt("sc-layout").selected_text(LAYOUTS[s.layout.min(LAYOUTS.len() - 1)].0).show_ui(ui, |ui| {
                // (Logic chooses the layout for the patch and maps every control)
                if ui.button("Automatic Smart Controls").clicked() {
                    s.layout = layout_for(app, v);
                    s.controls = default_controls(app, v, s.layout);
                    s.subview = 0;
                }
                ui.separator();
                let mut pick = None;
                for (k, l) in LAYOUTS.iter().enumerate().take(APP_LAYOUTS) {
                    if ui.add(egui::Button::selectable(s.layout == k, l.0)).clicked() {
                        pick = Some(k);
                    }
                }
                ui.separator();
                ui.menu_button_fit("App Layouts", |ui| {
                    for (k, l) in LAYOUTS.iter().enumerate().skip(APP_LAYOUTS) {
                        if ui.add(egui::Button::selectable(s.layout == k, l.0)).clicked() {
                            pick = Some(k);
                            ui.close();
                        }
                    }
                });
                if let Some(k) = pick.filter(|k| *k != s.layout) {
                    s.layout = k;
                    s.controls = default_controls(app, v, k);
                    s.subview = 0;
                }
                // (a summing stack subtrack: its main track's controls, scmain.rs)
                crate::scmain::layout_item(app, ui);
            });
        });
        ui.separator();
        let Some(c) = s.controls.get_mut(sel) else { return };
        ui.label(egui::RichText::new(format!("Screen Control {}", sel + 1)).color(look::text_dim()));
        ui.add(egui::TextEdit::singleline(&mut c.label).hint_text("Name"));
        ui.add_space(4.0);
        ui.label(egui::RichText::new("Parameter Mapping").strong());
        let mut remove = None;
        let mut swap: Option<(usize, usize)> = None;
        let n_maps = c.maps.len();
        let mut open_plugin: Option<Target> = None;
        let mut open_graph: Option<usize> = None;
        let mut clip_op: Option<(&str, usize)> = None;
        if c.maps.is_empty() {
            // the Name field: Unmapped (a click chooses the parameter)
            ui.menu_button_fit("Unmapped", |ui| {
                let mut t = Target::Volume;
                if param_menu(ui, &all, &mut t) {
                    c.maps.push(mapping_for(&all, t, c.kind));
                    if c.label.is_empty() {
                        c.label = all.iter().find(|x| x.0 == t).map(|x| x.2.name.clone()).unwrap_or_default();
                    }
                }
                ui.separator();
                mapping_menu_items(ui, &mut clip_op, 0, false);
            });
        }
        for (k, m) in c.maps.iter_mut().enumerate() {
            let path = all.iter().find(|x| x.0 == m.target).map(|x| x.1.clone()).unwrap_or_else(|| "Unmapped".into());
            ui.push_id(("map", k), |ui| {
                ui.horizontal(|ui| {
                    // the three-dot handle: drag up or down to reorder (the top one shows the
                    // control's values)
                    if n_maps > 1 {
                        let h = ui.add(egui::Label::new("⋮").sense(Sense::drag())).on_hover_text("Drag to reorder the mappings");
                        if h.dragged() {
                            let dy = h.total_drag_delta().map_or(0.0, |d| d.y);
                            if dy < -40.0 && k > 0 {
                                swap = Some((k, k - 1));
                            } else if dy > 40.0 && k + 1 < n_maps {
                                swap = Some((k, k + 1));
                            }
                        }
                    }
                    ui.menu_button_fit(crate::tracks::ellipsize(&path, 30), |ui| {
                        param_menu(ui, &all, &mut m.target);
                        ui.separator();
                        mapping_menu_items(ui, &mut clip_op, k, true);
                    });
                    if matches!(m.target, Target::Instrument(_) | Target::Effect(..)) && ui.small_button("🔌").on_hover_text("Open the plug-in window").clicked() {
                        open_plugin = Some(m.target);
                    }
                });
                let mut lo = m.lo.min(m.hi) * 100.0;
                let mut hi = m.lo.max(m.hi) * 100.0;
                let mut inv = m.lo > m.hi;
                let r1 = ui.add(egui::Slider::new(&mut hi, 0.0..=100.0).suffix("%").text("Range Max"));
                let r2 = ui.add(egui::Slider::new(&mut lo, 0.0..=100.0).suffix("%").text("Range Min"));
                let r3 = ui.checkbox(&mut inv, "Invert Range");
                if r1.changed() || r2.changed() || r3.changed() {
                    let (a, b) = (lo.min(hi) / 100.0, lo.max(hi) / 100.0);
                    (m.lo, m.hi) = if inv { (b, a) } else { (a, b) };
                }
                ui.horizontal(|ui| {
                    ui.label(if m.graph.is_linear() { "Scaling: Linear" } else { "Scaling: Curve" });
                    if ui.small_button("Open").on_hover_text("The parameter mapping graph").clicked() {
                        open_graph = Some(k);
                    }
                });
                ui.add_space(4.0);
            });
        }
        if let Some((a, b)) = swap {
            c.maps.swap(a, b);
        }
        if let Some(t) = open_plugin {
            run_open = Some(vec![t]);
        }
        if let Some(k) = open_graph {
            app.sc.graph.open = Some((v, sel, k));
        }
        if let Some((op, k)) = clip_op {
            match op {
                "Copy Mapping" => app.sc.map_clip = c.maps.get(k).map(|m| vec![*m]),
                "Copy All Mappings" => app.sc.map_clip = Some(c.maps.clone()),
                "Paste Mapping" => {
                    if let Some(m) = app.sc.map_clip.as_ref().and_then(|v| v.first()).copied() {
                        if k < c.maps.len() {
                            c.maps[k] = m;
                        } else {
                            c.maps.push(m);
                        }
                    }
                }
                "Paste Mappings" => {
                    if let Some(ms) = app.sc.map_clip.clone() {
                        c.maps = ms;
                    }
                }
                "Delete Mapping" => remove = Some(k),
                other => run = Some(if other == "Map all Controls" { "Map all Controls" } else { "Map all Unmapped Controls" }),
            }
        }
        if let Some(k) = remove.filter(|k| *k < c.maps.len()) {
            c.maps.remove(k);
        }
        ui.horizontal(|ui| {
            ui.menu_button_fit("Add Mapping", |ui| {
                let mut t = Target::Volume;
                if param_menu(ui, &all, &mut t) {
                    if !c.maps.iter().any(|m| m.target == t) {
                        c.maps.push(mapping_for(&all, t, c.kind));
                    }
                    if c.label.is_empty() {
                        c.label = all.iter().find(|x| x.0 == t).map(|x| x.2.name.clone()).unwrap_or_default();
                    }
                }
            });
            if ui.add(egui::Button::selectable(learning, "Learn")).on_hover_text("Learn Parameter Mapping: then move a parameter in a plug-in window or the channel strip").clicked() {
                run = Some("Learn Parameter Mapping");
            }
        });
        ui.separator();
        ui.label(egui::RichText::new("External Assignment").strong());
        ui.horizontal(|ui| {
            ui.label(match c.cc { Some(n) => format!("Controller {n}"), None => "Unassigned".into() });
            if ui.add(egui::Button::selectable(learning_cc, "Learn")).on_hover_text("Learn External Assignment: then move a control on your MIDI controller").clicked() {
                run = Some("Learn External Assignment");
            }
            if c.cc.is_some() && ui.small_button("✕").clicked() {
                c.cc = None;
            }
        });
    });
    if s != before {
        app.sc.screens.insert(v, s);
        app.dirty = true;
    }
    if let Some(cmd) = run {
        app.sc.selected = sel;
        command(app, cmd);
    }
    if let Some(ts) = run_open {
        open_plugin_windows(app, v, &ts);
    }
}

/// The mapping pop-up's commands (Add Mapping is its own menu).
fn mapping_menu_items<'a>(ui: &mut egui::Ui, op: &mut Option<(&'a str, usize)>, k: usize, mapped: bool) {
    for (name, needs) in [("Copy Mapping", true), ("Paste Mapping", false), ("Copy All Mappings", true), ("Paste Mappings", false), ("Delete Mapping", true), ("Map all Controls", false), ("Map all Unmapped Controls", false)] {
        let name: &'a str = name;
        if ui.add_enabled(mapped || !needs, egui::Button::new(name)).clicked() {
            *op = Some((name, k));
            ui.close();
        }
    }
}

/// Open Plug-in Window for a screen control: every plug-in its mappings reach (the instrument,
/// the Audio FX).
pub fn open_plugin_windows(app: &mut App, v: View, targets: &[Target]) {
    let mut any = false;
    for t in targets {
        match (*t, v) {
            (Target::Instrument(_), View::Track(tr)) => {
                app.plugin_window = Some(tr);
                any = true;
            }
            (Target::Effect(k, _), _) => {
                app.mix.fx_window = Some((v.strip(), k));
                any = true;
            }
            _ => {}
        }
    }
    if !any {
        app.tell("This screen control moves no plug-in parameter");
    }
}

/// A screen control's shortcut menu (Control-click): Open Plug-in Window.
fn control_menu(app: &mut App, ctx: &egui::Context) {
    let Some((v, ci, pos)) = app.sc.ctx_menu else { return };
    let targets: Vec<Target> = app.sc.screens.get(&v).and_then(|s| s.controls.get(ci)).map_or(Vec::new(), |c| c.maps.iter().map(|m| m.target).filter(|t| matches!(t, Target::Instrument(_) | Target::Effect(..))).collect());
    let mut close = false;
    let resp = egui::Area::new(egui::Id::unique("sc-ctl-menu")).fixed_pos(pos).order(egui::Order::Foreground).show(ctx, |ui| {
        egui::Frame::menu(ui.style()).show(ui, |ui| {
            ui.set_min_width(180.0);
            if ui.add_enabled(!targets.is_empty(), egui::Button::new("Open Plug-in Window")).clicked() {
                open_plugin_windows(app, v, &targets);
                close = true;
            }
        });
    });
    if close || (ctx.input(|i| i.pointer.any_pressed()) && !resp.response.contains_pointer()) {
        app.sc.ctx_menu = None;
    }
}

/// The parameter chooser (grouped by the path's first part); true when one was picked.
fn param_menu(ui: &mut egui::Ui, all: &[(Target, String, ParamInfo)], target: &mut Target) -> bool {
    let mut groups: Vec<String> = Vec::new();
    for x in all {
        let g = x.1.split(" ▸ ").next().unwrap_or("").to_string();
        if !groups.contains(&g) {
            groups.push(g);
        }
    }
    let mut picked = false;
    for g in groups {
        ui.menu_button_fit(g.clone(), |ui| {
            egui::ScrollArea::vertical().max_height(360.0).show(ui, |ui| {
                for x in all.iter().filter(|x| x.1.starts_with(&format!("{g} ▸ "))) {
                    if ui.add(egui::Button::selectable(*target == x.0, &x.2.name)).clicked() {
                        *target = x.0;
                        picked = true;
                        ui.close();
                    }
                }
            });
        });
    }
    picked
}

/// Window ▸ Open Smart Controls.
pub fn window(app: &mut App, ctx: &egui::Context) {
    crate::scgraph::window(app, ctx);
    control_menu(app, ctx);
    if !app.sc.window {
        return;
    }
    let mut open = true;
    egui::Window::new("Smart Controls").open(&mut open).default_size(vec2(860.0, 230.0)).resizable(true).show(ctx, |ui| {
        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width().max(640.0), ui.available_height().max(200.0)), Sense::hover());
        show(app, ui, r);
    });
    if !open {
        app.sc.window = false;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn articulation_mappings_start_at_one() {
        let info = ParamInfo { name: "Articulation ID".into(), min: 0.0, max: 4.0, default: 0.0, unit: lg_dsp::Unit::None, value: 0.0 };
        let all = vec![(Target::Articulation, "Non-automatable ▸ Main ▸ Articulation ID".to_string(), info)];
        let b = mapping_for(&all, Target::Articulation, Kind::Button);
        // a button: IDs 1 and 2; a knob: 1 to the highest
        assert_eq!((b.param_share(0.0) * 4.0, b.param_share(1.0) * 4.0), (1.0, 2.0));
        let k = mapping_for(&all, Target::Articulation, Kind::Knob);
        assert_eq!((k.param_share(0.0) * 4.0, k.param_share(1.0) * 4.0), (1.0, 4.0));
        assert_eq!(mapping_for(&all, Target::Volume, Kind::Knob).lo, 0.0);
    }

    #[test]
    fn mapping_ranges() {
        let m = Mapping { lo: 0.25, hi: 0.75, ..Mapping::new(Target::Volume) };
        assert_eq!(m.param_share(0.0), 0.25);
        assert_eq!(m.param_share(1.0), 0.75);
        assert!((m.control_value(0.5) - 0.5).abs() < 1e-6);
        // inverted
        let m = Mapping { lo: 1.0, hi: 0.0, ..Mapping::new(Target::Volume) };
        assert_eq!(m.param_share(0.0), 1.0);
        assert!((m.control_value(0.25) - 0.75).abs() < 1e-6);
    }

    #[test]
    fn automatic_follows_the_measured_picks() {
        for (_, l) in AUTO_MEASURED {
            assert!(LAYOUTS.iter().any(|x| x.0 == *l), "{l}");
        }
        assert_eq!(AUTO_MEASURED.len(), 10);
    }

    #[test]
    fn own_instruments_get_their_controls() {
        for name in ["Meow", "Meow Kitten", "Monk", "Monk Choir"] {
            let mut app = crate::tm::test_app();
            app.choose_patch(0, "Synthesizer", name);
            let v = View::Track(0);
            let s = screen(&mut app, v);
            let mapped: Vec<&Control> = s.controls.iter().filter(|c| c.maps.iter().any(|m| matches!(m.target, Target::Instrument(_)))).collect();
            assert!(mapped.len() >= 8, "{name}: {:?}", s.controls);
            let want = if name.starts_with("Meow") { "Meow" } else { "Vowel X" };
            let ci = s.controls.iter().position(|c| c.label == want).unwrap();
            let all = parameters(&app, v);
            let before = control_value(&s.controls[ci], &all).unwrap();
            let to = if before > 0.5 { 0.1 } else { 0.9 };
            move_control(&mut app, v, ci, to);
            let after = control_value(&s.controls[ci], &parameters(&app, v)).unwrap();
            assert!((after - to).abs() < 0.02, "{name}: {before} -> {after}");
        }
        // any other patch change makes a new screen (no stale mappings)
        let mut app = crate::tm::test_app();
        let a = screen(&mut app, View::Track(0));
        app.choose_patch(0, "Synthesizer", "Meow");
        assert_ne!(screen(&mut app, View::Track(0)).controls, a.controls);
    }

    #[test]
    fn layouts_and_views() {
        assert!(LAYOUTS.iter().all(|l| l.1 + l.2 > 0));
        // Logic 13's list: 25 in the main list, the rest under App Layouts (72 in all)
        assert_eq!((APP_LAYOUTS, LAYOUTS.len()), (25, 75));
        assert!(LAYOUTS.iter().any(|l| l.0 == "Modern Synth 12" && l.1 == 12));
        assert_eq!(LAYOUTS.iter().find(|l| l.0 == "Electric Piano 8").map(|l| l.1), Some(8));
        assert_eq!(layout_kind("Aux Channel"), "Audio Effects");
        assert_eq!(layout_kind("Master Channel Basic"), "Master Effects");
        assert_eq!(layout_kind("Vintage B3 Organ"), "Keyboard");
        assert_eq!(View::Master.strip(), crate::mixstate::MASTER);
        assert_eq!(View::Aux(2).strip(), crate::mixer::AUX + 2);
    }
}
