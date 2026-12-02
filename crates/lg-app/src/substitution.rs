//! What Studio plays for a Logic project's plug-ins, and the sheet that says so.
//!
//! Matching: a plug-in is known by its Audio Unit code (manufacturer | subtype | version, read
//! from its AuCU chunk: lg_core::unitcode) through Logic's own table (lg_dsp::registry), the name
//! its slot shows only when there is no code. An Apple instrument Studio has no stand-in for
//! plays the nearest family of Studio's own instruments (sampled lg-sounds sets and lg-synth),
//! chosen from Logic's name for it, the patch (track) name and the Sampler instrument's name,
//! never a General MIDI guess. A Logic Sampler whose instrument's samples are in the user's
//! imported Apple Sound Library (File ▸ Import ▸ Apple Sound Library…) plays those samples, and
//! Apple Loops the project uses without a copy are found in the library's loops.
//!
//! The sheet (File ▸ Project Management ▸ Plug-in Substitutions…) lists, per track, each
//! plug-in Studio replaces, what plays a nearest-family sound, what uses the user's Apple
//! library and what isn't available (an effect left out, a third-party plug-in kept for Logic).
//! It shows by itself the first time a project opens (remembered per project in
//! ~/.config/bramble-studio/substitutions-seen.txt). Saving back to Logic keeps every original
//! plug-in and its settings (writeback.rs). Missing effects are dimmed and italic in the Mixer.
//!
//! Checks: LG_SUBST_SHOW=1 shows the sheet on open in an automated run.

use crate::app::App;
use lg_core::unitcode::{UnitCode, UnitInfo};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

pub const COMMANDS: &[&str] = &["Plug-in Substitutions…"];

/// How a plug-in plays in Studio.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// Studio's own stand-in for this very plug-in.
    Matched,
    /// No stand-in: the nearest family of Studio's instruments plays.
    Family,
    /// The real samples, from the user's imported Apple Sound Library.
    Library,
    /// An Apple effect Studio doesn't have: left out of playback.
    Missing,
    /// A third-party plug-in: not played here, kept for Logic.
    ThirdParty,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub track: usize,
    pub track_name: String,
    /// Logic's name for the plug-in (or the Apple Loop's file).
    pub logic: String,
    /// What plays it in Studio (empty: nothing).
    pub studio: String,
    pub kind: Kind,
    pub instrument: bool,
}

/// One slot's plug-in as the project has it.
#[derive(Clone, Debug, Default)]
pub struct Slot {
    pub shown: String,
    pub code: Option<UnitCode>,
    pub exs: Option<std::sync::Arc<Vec<u8>>>,
    /// The library EXS instrument a Sampler only names (GarageBand for iOS).
    pub exs_name: Option<String>,
    /// The patch the channel was set up from, when the project names one.
    pub patch: Option<String>,
}

// ---- matching

/// Logic's name for a slot's plug-in: by its code, else the name it shows.
pub fn logic_name(slot: &Slot) -> String {
    slot.code.as_ref().and_then(|c| lg_dsp::registry::logic_name(&c.mfr, c.subtype, c.version, &slot.shown)).map(str::to_string).unwrap_or_else(|| slot.shown.clone())
}

/// Whether a slot holds a third party's plug-in.
pub fn third_party(slot: &Slot) -> bool {
    slot.code.as_ref().is_some_and(|c| !lg_dsp::registry::is_apple(&c.mfr))
}

/// Whether Studio has an instrument for this name (without building it).
pub fn has_instrument(name: &str) -> bool {
    let n = name.trim();
    if n.is_empty() {
        return false;
    }
    if n.contains('\u{1f}') || lg_host::parse_studio_name(n).is_some() {
        return true;
    }
    const ALSO: &[&str] = &[
        "Studio Strings", "Studio Horns", "Studio Bass", "Studio Piano", "Drum Kit Designer", "Drum Kits", "Drum Kit", "Drum Synth", "Bass", "Strings", "Horns", "Woodwind", "Voice", "Guitar", "Tuned Percussion",
        "Sampler", "Sampler (Multi-Sample)", "EXS24", "Quick Sampler (Single Sample)", "Quick Sampler", "Electric Piano", "E-Piano", "Vintage B3", "Tonewheel Organ", "Electric Clav", "EVOC 20 PS",
    ];
    ALSO.contains(&n)
        || [lg_synth::utility::KLOPFGEIST, lg_synth::utility::TEST_OSCILLATOR, lg_synth::utility::EXTERNAL_INSTRUMENT].contains(&n)
        || lg_synth::list().iter().any(|i| i.name == n || i.logic_names.contains(&n))
        || lg_synth::legacy::variant_of(n).is_some()
        || lg_synth::legacy_gm::kind_of(n).is_some()
        || lg_synth::sampled::sound_for_plugin(n).is_some()
}

/// Whether Studio has an effect for this name (built once per name and remembered).
pub fn has_effect(name: &str) -> bool {
    let n = name.trim();
    if n.is_empty() || n == "Channel EQ" {
        return true;
    }
    static SEEN: OnceLock<Mutex<std::collections::HashMap<String, bool>>> = OnceLock::new();
    let m = SEEN.get_or_init(Default::default);
    if let Some(v) = m.lock().ok().and_then(|g| g.get(n).copied()) {
        return v;
    }
    let v = lg_host::parse_studio_name(n).is_some() || lg_fx::by_logic_name(n, 48_000.0).is_some();
    if let Ok(mut g) = m.lock() {
        g.insert(n.to_string(), v);
    }
    v
}

/// The name Studio shows for its stand-in of a Logic instrument.
pub fn studio_instrument_name(logic: &str) -> String {
    lg_synth::list().iter().find(|i| i.logic_names.contains(&logic.trim())).map(|i| i.name.to_string()).unwrap_or_else(|| logic.to_string())
}

/// The nearest family among Studio's own instruments for words from Logic (plug-in name,
/// patch name, Sampler instrument): (the instrument to build, the family as the sheet says it).
pub fn family_standin(words: &str) -> (&'static str, &'static str) {
    let n = format!(" {} ", words.to_lowercase());
    let has = |w: &[&str]| w.iter().any(|x| n.contains(x));
    // ("808 Bass" is a bass: the machine's number alone doesn't make a kit)
    let machine_bass = has(&["bass"]) && !has(&["drum", " kit", "beat", "snare", "kick"]);
    if has(&["drum", " kit", "beat", "percussion kit", "snare", "kick", "808", "909", "breakbeat"]) && !machine_bass {
        ("Drum Kit Designer", "Drums")
    } else if has(&["mellotron"]) {
        ("Vintage Mellotron", "Mellotron")
    } else if has(&["rhodes", "wurli", "electric piano", "e-piano", "suitcase", " ep ", "tine"]) {
        ("Vintage Electric Piano", "Electric piano")
    } else if has(&["clav"]) {
        ("Vintage Clav", "Clavinet")
    } else if has(&["organ", "tonewheel", " b3", "hammond"]) {
        ("Vintage B3 Organ", "Organ")
    } else if has(&["piano", "grand", "steinway", "keys"]) {
        ("Piano", "Piano")
    } else if has(&["bass"]) {
        ("Bass", "Bass")
    } else if has(&["guitar", "strum", "nylon", "steel string", "banjo", "mandolin", "ukulele", "harp"]) {
        ("Guitar", "Guitar")
    } else if has(&["string", "violin", "viola", "cello", "orchestra", "ensemble", "pizzicato"]) {
        ("Strings", "Strings")
    } else if has(&["brass", "horn", "trumpet", "trombone", "tuba"]) {
        ("Horns", "Brass")
    } else if has(&["flute", "clarinet", "oboe", "bassoon", "woodwind", "sax", "recorder"]) {
        ("Woodwind", "Woodwind")
    } else if has(&["choir", "vocal", "voice", "vox", "aah", "ooh"]) {
        ("Voice", "Voices")
    } else if has(&["mallet", "marimba", "vibra", "xylo", "glock", "bell", "celest", "kalimba", "tuned perc"]) {
        ("Tuned Percussion", "Tuned percussion")
    } else if has(&["pad", "atmos", "ambient", "texture", "drone", "evolving", "hybrid", "morph"]) {
        ("Alchemy", "Synth pad")
    } else if has(&["synth", "lead", "arp", "saw", "pluck", "analog", "retro", "stab", "seq"]) {
        ("Retro Synth", "Synth")
    } else {
        ("Piano", "Keyboard")
    }
}

/// Whether the samples of an EXS instrument are found (at their Mac paths inside the imported
/// library); with the instrument's name.
fn exs_found(exs: &[u8]) -> (String, bool) {
    crate::soundimport::ensure_roots();
    let Some(inst) = lg_synth::sampler::parse_exs(exs) else { return (String::new(), false) };
    let found = !inst.samples.is_empty()
        && inst.samples.iter().any(|s| {
            let f = if s.file.is_empty() { &s.name } else { &s.file };
            let p = Path::new(&s.path).join(f);
            p.is_file() || lg_synth::sampler::reroot(&p).is_some()
        });
    (inst.name, found)
}

/// Where a project Sampler's own instrument is kept as a file for Studio's Sampler.
fn exs_cache(exs: &[u8]) -> Option<PathBuf> {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    exs.hash(&mut h);
    let base = std::env::var_os("XDG_CACHE_HOME").map(PathBuf::from).or_else(|| std::env::var_os("HOME").map(|x| PathBuf::from(x).join(".cache")))?;
    let f = base.join("bramble-studio").join("exs").join(format!("{:016x}.exs", h.finish()));
    if !f.is_file() {
        std::fs::create_dir_all(f.parent()?).ok()?;
        std::fs::write(&f, exs).ok()?;
    }
    Some(f)
}

/// What a track's instrument slot plays: (the engine's instrument name, the sheet's row).
/// `library`: the Sampler's samples were found in the imported library (exs_found).
pub fn resolve_instrument(slot: &Slot, track_name: &str, exs: Option<(&str, bool)>) -> (String, Kind, String) {
    let logic = logic_name(slot);
    let words = |extra: &str| format!("{logic} {track_name} {extra}");
    if third_party(slot) {
        let (ins, fam) = family_standin(&words(""));
        return (ins.into(), Kind::ThirdParty, format!("{} ({fam})", studio_instrument_name(ins)));
    }
    let sampler = logic.starts_with("Sampler") || logic.starts_with("Quick Sampler") || logic == "EXS24";
    if sampler {
        if let Some((name, found)) = exs {
            if found {
                return (String::new(), Kind::Library, if name.is_empty() { "Sampler".into() } else { format!("Sampler: {name}") });
            }
            let (ins, fam) = family_standin(&words(name));
            return (ins.into(), Kind::Family, format!("{} ({fam})", studio_instrument_name(ins)));
        }
    }
    if has_instrument(&logic) && !sampler {
        return (logic.clone(), Kind::Matched, studio_instrument_name(&logic));
    }
    let (ins, fam) = family_standin(&words(""));
    (ins.into(), Kind::Family, format!("{} ({fam})", studio_instrument_name(ins)))
}

/// What an effect slot plays: the sheet's kind and Studio's name for it.
pub fn resolve_effect(slot: &Slot) -> (Kind, String) {
    let logic = logic_name(slot);
    if third_party(slot) {
        return (Kind::ThirdParty, String::new());
    }
    if has_effect(&logic) {
        return (Kind::Matched, lg_fx::shown(lg_fx::logic_name(&logic)).to_string());
    }
    if has_effect(&slot.shown) {
        return (Kind::Matched, lg_fx::shown(lg_fx::logic_name(&slot.shown)).to_string());
    }
    (Kind::Missing, String::new())
}

// ---- the project's slots

fn unit_of<'a>(units: &'a [UnitInfo], u: &lg_core::plugin::Plugin) -> Option<&'a UnitInfo> {
    units.iter().find(|x| x.channel == u.channel && x.slot == u.slot && x.name == u.name).or_else(|| units.iter().find(|x| x.name == u.name && x.code.is_some()))
}

fn slot_of(app: &App, u: &lg_core::plugin::Plugin) -> Slot {
    let units = app.project.as_ref().map(|p| p.units.as_slice()).unwrap_or(&[]);
    let info = unit_of(units, u);
    Slot { shown: u.name.clone(), code: info.and_then(|i| i.code.clone()), exs: info.and_then(|i| i.exs.clone()), exs_name: info.and_then(|i| i.exs_name.clone()), patch: info.and_then(|i| i.patch.clone()) }
}

/// What plays a track's instrument slot: `resolve_instrument`, except that a slot whose own
/// settings aren't in the project (an Alchemy saved as its preset, a Sampler naming a library
/// instrument we don't have) plays the stand-in for the patch the channel was set up from when
/// Studio knows that patch; a Sampler that only names its instrument is matched by that name.
fn resolve_slot(app: &App, t: &lg_core::project::Track, u: &lg_core::plugin::Plugin) -> (String, Kind, String) {
    let slot = slot_of(app, u);
    let exs = slot.exs.as_ref().map(exs_cached).or_else(|| slot.exs_name.clone().map(|n| (n, false)));
    let words = match &slot.patch {
        Some(p) => format!("{} {p}", track_words(t)),
        None => track_words(t),
    };
    let logic = logic_name(&slot);
    let sampler = logic.starts_with("Sampler") || logic.starts_with("Quick Sampler") || logic == "EXS24";
    let library = exs.as_ref().is_some_and(|e| e.1);
    if let Some(p) = slot.patch.as_deref().filter(|p| lg_synth::patches::patch(p).is_some()) {
        // (Alchemy / Sample Alchemy keep their whole preset in the state: their own stand-in plays it)
        let own_preset = u.state.as_deref().is_some_and(|st| st.windows(14).any(|w| w == b"<alchemypreset" || w == b"<quickalchemyp"));
        if !third_party(&slot) && u.params.is_empty() && !library && !own_preset && (sampler || has_instrument(&logic)) {
            return (p.to_string(), Kind::Family, format!("{p} (patch stand-in)"));
        }
    }
    resolve_instrument(&slot, &words, exs.as_ref().map(|(n, f)| (n.as_str(), *f)))
}

fn exs_cached(exs: &std::sync::Arc<Vec<u8>>) -> (String, bool) {
    static SEEN: OnceLock<Mutex<std::collections::HashMap<usize, (String, bool)>>> = OnceLock::new();
    let m = SEEN.get_or_init(Default::default);
    let key = std::sync::Arc::as_ptr(exs) as usize;
    if let Some(v) = m.lock().ok().and_then(|g| g.get(&key).cloned()) {
        return v;
    }
    let v = exs_found(exs);
    if let Ok(mut g) = m.lock() {
        g.insert(key, v.clone());
    }
    v
}

/// Whether notes look like a drum part: most on General MIDI drum keys (35–59), two of kick,
/// snare/clap and hi-hat among them, on few distinct keys, some hits together.
pub fn looks_like_drums(notes: &[lg_core::events::Note]) -> bool {
    if notes.len() < 4 {
        return false;
    }
    let on_kit = notes.iter().filter(|n| (35..=59).contains(&n.pitch)).count();
    let any = |keys: &[u8]| notes.iter().any(|n| keys.contains(&n.pitch));
    let groups = [any(&[35, 36]), any(&[37, 38, 39, 40]), any(&[42, 44, 46])].iter().filter(|x| **x).count();
    let mut keys: Vec<u8> = notes.iter().map(|n| n.pitch).collect();
    keys.sort_unstable();
    keys.dedup();
    // (hits together, as a kick with a hat: a bass line on the same keys plays one note at a time)
    let mut starts: Vec<u32> = notes.iter().map(|n| n.pos).collect();
    starts.sort_unstable();
    let together = starts.windows(2).filter(|w| w[0] == w[1]).count();
    on_kit * 10 >= notes.len() * 7 && groups >= 2 && keys.len() <= 16 && together * 10 >= notes.len()
}

/// Words that tell a track's family: its name, its first region's name, the patch folder of
/// either (a drum kit patch such as a Drummer's kit), and "drums" when its notes are a drum part
/// (an imported GarageBand track named "Inst 4" playing a kit).
pub fn track_words(t: &lg_core::project::Track) -> String {
    let region = t.regions.iter().find(|r| r.audio.is_none()).map(|r| r.name.as_str()).unwrap_or("");
    let mut w = format!("{} {region}", t.name);
    use lg_synth::patches::{family, Cat};
    let kit = |n: &str| matches!(family(n), Some(Cat::AcousticDrums | Cat::ElectronicDrums | Cat::Percussion));
    let notes: Vec<lg_core::events::Note> = t.regions.iter().flat_map(|r| r.notes.iter().cloned()).take(2000).collect();
    if kit(&t.name) || kit(region) || looks_like_drums(&notes) {
        w.push_str(" drums");
    }
    w
}

/// The engine's instrument for a track's instrument plug-in (app.rs instrument_for).
pub fn engine_instrument(app: &App, t: &lg_core::project::Track, u: &lg_core::plugin::Plugin) -> String {
    let slot = slot_of(app, u);
    let (name, kind, _) = resolve_slot(app, t, u);
    if kind == Kind::Library {
        if let Some(f) = slot.exs.as_deref().and_then(|b| exs_cache(b)) {
            return crate::soundlib::sampler_choice("Sampler", &[(0, f)]);
        }
    }
    // a Sampler / Quick Sampler whose samples aren't here: Studio's Sampler with the matched
    // Bramble sound of its family (the instrument's settings from Logic's state then apply,
    // units::logic_state), the family's own stand-in where no sampled sound matches
    let logic = logic_name(&slot);
    if kind == Kind::Family && (logic.starts_with("Sampler") || logic.starts_with("Quick Sampler") || logic == "EXS24") {
        if let Some(sound) = lg_synth::sampled::sound_for_plugin(&name).filter(|_| lg_sounds::root().is_some()) {
            return format!("Sampler\u{1f}sound:{}", sound.id);
        }
    }
    name
}

/// The engine's instrument for a track without an instrument plug-in: the patch named as the
/// track when Studio knows it, else the nearest family.
/// engine_patch for a track: the patch named as the track, else the family its words and notes
/// tell (track_words).
pub fn engine_patch_track(t: &lg_core::project::Track) -> String {
    if has_instrument(&t.name) || lg_synth::patches::patch(&t.name).is_some() {
        t.name.clone()
    } else {
        family_standin(&track_words(t)).0.to_string()
    }
}

pub fn engine_patch(name: &str) -> String {
    if has_instrument(name) || lg_synth::patches::patch(name).is_some() {
        name.to_string()
    } else {
        family_standin(name).0.to_string()
    }
}

/// The engine's name for an effect (stripfmt.rs engine_inserts): Logic's name from its code
/// when Studio has that effect, else the shown name.
pub fn engine_effect(app: &App, u: &lg_core::plugin::Plugin) -> String {
    let slot = slot_of(app, u);
    if slot.code.is_none() {
        return u.name.clone();
    }
    let logic = logic_name(&slot);
    if logic != u.name && has_effect(&logic) { logic } else { u.name.clone() }
}

/// Whether a Mixer slot's effect is unavailable here (drawn dimmed and italic).
pub fn effect_missing(app: &App, u: &lg_core::plugin::Plugin) -> bool {
    !u.name.is_empty() && resolve_effect(&slot_of(app, u)).0 != Kind::Matched
}

/// The sheet's rows for the open project.
pub fn rows(app: &App) -> Vec<Row> {
    let Some(p) = app.project.as_ref() else { return Vec::new() };
    let mut out = Vec::new();
    for (i, t) in p.tracks.iter().enumerate() {
        if app.instrument_choice.contains_key(&i) {
            continue;
        }
        let row = |logic: String, studio: String, kind: Kind, instrument: bool| Row { track: i, track_name: t.name.clone(), logic, studio, kind, instrument };
        if t.kind != lg_core::project::TrackKind::Audio {
            if let Some(u) = t.plugins.iter().find(|u| u.slot == 2 && !u.name.is_empty()) {
                let slot = slot_of(app, u);
                if slot.shown != "Klopfgeist" {
                    let (_, kind, studio) = resolve_slot(app, t, u);
                    out.push(row(logic_name(&slot), studio, kind, true));
                }
            }
        }
        for u in crate::mixstate::inserts(app, i) {
            if u.name.is_empty() {
                continue;
            }
            let slot = slot_of(app, &u);
            let (kind, studio) = resolve_effect(&slot);
            out.push(row(logic_name(&slot), studio, kind, false));
        }
        for r in &t.regions {
            if let Some(a) = &r.audio {
                if loop_rows().lock().ok().is_some_and(|g| g.contains(&a.file)) && !out.iter().any(|x| x.track == i && x.logic == file_label(&a.file)) {
                    out.push(row(file_label(&a.file), "Imported Loop".into(), Kind::Library, false));
                }
            }
        }
    }
    out
}

fn file_label(p: &Path) -> String {
    p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default()
}

// ---- Apple Loops from the library

/// The audio files found in the imported library on open (shown as library rows).
fn loop_rows() -> &'static Mutex<Vec<PathBuf>> {
    static S: OnceLock<Mutex<Vec<PathBuf>>> = OnceLock::new();
    S.get_or_init(Default::default)
}

/// Every file under `dir` by name (a few levels; the library's loops).
fn index(dir: &Path, depth: usize, out: &mut std::collections::HashMap<std::ffi::OsString, PathBuf>) {
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    for e in rd.flatten() {
        let p = e.path();
        if p.is_dir() {
            if depth > 0 {
                index(&p, depth - 1, out);
            }
        } else if let Some(n) = p.file_name() {
            out.entry(n.to_os_string()).or_insert(p);
        }
    }
}

/// Points a project's audio regions whose files are missing at the same files in the
/// imported library (Apple Loops used without a copy); returns how many were found.
pub fn find_in_library(p: &mut lg_core::project::Project, library_dirs: &[PathBuf]) -> Vec<PathBuf> {
    let missing = p.tracks.iter().flat_map(|t| t.regions.iter()).filter_map(|r| r.audio.as_ref()).any(|a| !a.file.is_file());
    if !missing || library_dirs.is_empty() {
        return Vec::new();
    }
    let mut idx = std::collections::HashMap::new();
    for d in library_dirs {
        index(d, 8, &mut idx);
    }
    let mut found = Vec::new();
    for t in &mut p.tracks {
        for r in &mut t.regions {
            if let Some(a) = &mut r.audio {
                if !a.file.is_file() {
                    if let Some(f) = a.file.file_name().and_then(|n| idx.get(n)) {
                        a.file = f.clone();
                        found.push(f.clone());
                    }
                }
            }
        }
    }
    found
}

// ---- once per project

fn seen_file() -> Option<PathBuf> {
    // (checks don't touch the user's settings)
    if std::env::var_os("LG_SNAP").is_some() {
        return None;
    }
    let base = std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from).or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))?;
    Some(base.join("bramble-studio").join("substitutions-seen.txt"))
}

/// Whether `key` is in the seen list's text; the text with it added.
pub fn note_seen(text: &str, key: &str) -> (bool, String) {
    if text.lines().any(|l| l == key) {
        return (true, text.to_string());
    }
    let mut t = text.to_string();
    if !t.is_empty() && !t.ends_with('\n') {
        t.push('\n');
    }
    t += key;
    t.push('\n');
    (false, t)
}

#[derive(Default)]
struct Sheet {
    open: bool,
}

fn sheet_state() -> &'static Mutex<Sheet> {
    static S: OnceLock<Mutex<Sheet>> = OnceLock::new();
    S.get_or_init(Default::default)
}

fn show() {
    if let Ok(mut s) = sheet_state().lock() {
        s.open = true;
    }
}

/// A project Studio made (its first Save): it never shows the sheet by itself.
pub fn mark_made_here(alt: &Path) {
    let d = alt.join(crate::hosting::OWN_DIR);
    let _ = std::fs::create_dir_all(&d);
    let _ = std::fs::write(d.join("made-here"), "This project was made in Echoes Pro Studio.\n");
}

pub(crate) fn made_here(app: &App) -> bool {
    app.file.as_ref().is_some_and(|(alt, _)| alt.join(crate::hosting::OWN_DIR).join("made-here").exists())
}

/// Whether the sheet shows by itself on opening: a project made in Logic (not here) where
/// something plays differently (a nearest sound, a missing effect, a third-party plug-in, the
/// user's library). When every plug-in has Studio's own version there's nothing to tell.
pub fn worth_showing(rows: &[Row], made_here: bool) -> bool {
    !made_here && rows.iter().any(|r| r.kind != Kind::Matched)
}

/// After a project opened (app.rs open_path): its Apple Loops from the library, and the sheet
/// the first time this project opens (`worth_showing`).
pub fn after_open(app: &mut App, path: &Path) {
    let lib = crate::soundimport::library().filter(|l| l.present());
    let dirs: Vec<PathBuf> = lib.iter().flat_map(|l| l.loops_dir().into_iter().chain(std::iter::once(l.root.clone()))).collect();
    let found = app.project.as_mut().map(|p| find_in_library(p, &dirs)).unwrap_or_default();
    if let Ok(mut g) = loop_rows().lock() {
        *g = found.clone();
    }
    if !found.is_empty() {
        app.load_engine();
    }
    if !worth_showing(&rows(app), made_here(app)) {
        return;
    }
    let forced = std::env::var_os("LG_SUBST_SHOW").is_some();
    if app.automated && !forced {
        return;
    }
    let key = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf()).display().to_string();
    let first = match seen_file() {
        Some(f) => {
            let (seen, text) = note_seen(&std::fs::read_to_string(&f).unwrap_or_default(), &key);
            if !seen {
                if let Some(d) = f.parent() {
                    let _ = std::fs::create_dir_all(d);
                }
                let _ = std::fs::write(&f, text);
            }
            !seen
        }
        None => forced,
    };
    if first {
        show();
    }
}

pub fn command(_app: &mut App, name: &str) -> bool {
    if COMMANDS.contains(&name) {
        show();
        return true;
    }
    false
}

// ---- the sheet

pub fn sheet(app: &mut App, ctx: &egui::Context) {
    if !sheet_state().lock().is_ok_and(|s| s.open) {
        return;
    }
    let rows = rows(app);
    let mut title = app.project.as_ref().map(|p| p.name.clone()).unwrap_or_default();
    if made_here(app) {
        title.insert(0, '\u{1}');
    }
    let library = crate::soundimport::library().is_some_and(|l| l.present());
    let mut close = false;
    let mut import = false;
    egui::Modal::new(egui::Id::new("plugin-substitutions")).show(ctx, |ui| sheet_ui(ui, &title, &rows, library, &mut close, &mut import));
    if close || import {
        if let Ok(mut s) = sheet_state().lock() {
            s.open = false;
        }
    }
    if import {
        crate::soundimport::command(app, "Import Apple Sound Library…");
    }
}

/// The sheet's text for a kind (its group heading and one-line explanation).
pub fn heading(kind: Kind) -> (&'static str, &'static str) {
    match kind {
        Kind::Missing => ("Not available", "Left out of playback here. The plug-in and its settings stay in the project."),
        Kind::ThirdParty => ("Third-party plug-ins", "Not played here. Kept as they are for Logic Pro."),
        Kind::Family => ("Played by the nearest sound", "Echoes has no version of these instruments, so the closest of its own sounds plays them."),
        Kind::Library => ("Using your Mac library", "Played from the Mac sound library you imported."),
        Kind::Matched => ("Played by Echoes’ own plug-ins", "Each plays through Echoes’ version, with the project’s settings."),
    }
}

/// The groups in the sheet's order, with their rows.
pub fn groups(rows: &[Row]) -> Vec<(Kind, Vec<&Row>)> {
    [Kind::Missing, Kind::ThirdParty, Kind::Family, Kind::Library, Kind::Matched]
        .into_iter()
        .map(|k| (k, rows.iter().filter(|r| r.kind == k).collect::<Vec<_>>()))
        .filter(|(_, v)| !v.is_empty())
        .collect()
}

fn sheet_ui(ui: &mut egui::Ui, project: &str, rows: &[Row], library: bool, close: &mut bool, import: &mut bool) {
    use crate::look;
    use egui::{RichText, vec2};
    ui.set_width(560.0);
    let (here, project) = match project.strip_prefix('\u{1}') {
        Some(p) => (true, p),
        None => (false, project),
    };
    let problems = rows.iter().filter(|r| matches!(r.kind, Kind::Missing | Kind::ThirdParty)).count();
    ui.horizontal(|ui| {
        let (r, _) = ui.allocate_exact_size(vec2(40.0, 40.0), egui::Sense::hover());
        crate::glyphs::paint(ui.painter(), r, crate::glyphs::ph::PUZZLE_PIECE, 34.0, look::accent());
        ui.add_space(6.0);
        ui.vertical(|ui| {
            let head = if problems > 0 { format!("Some plug-ins in “{project}” aren’t available in Echoes") } else { format!("“{project}” plays with Echoes’ plug-ins") };
            ui.label(RichText::new(head).strong().size(13.0));
            ui.add_space(2.0);
            let body = if here {
                "These are the plug-ins on this project’s channels and what plays them in Echoes."
            } else {
                "Echoes plays this Logic Pro project with its own instruments and effects. Nothing is removed: the original plug-ins and their settings stay in the file, so it still opens in Logic Pro as before. You don’t need to do anything."
            };
            ui.label(RichText::new(body).size(11.0).color(look::text_dim()));
        });
    });
    ui.add_space(8.0);
    egui::Frame::new().fill(look::list_bg()).stroke(egui::Stroke::new(1.0, look::line())).corner_radius(6.0).inner_margin(egui::Margin::symmetric(10, 8)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        egui::ScrollArea::vertical().max_height(320.0).auto_shrink([false, true]).show(ui, |ui| {
            for (n, (kind, list)) in groups(rows).into_iter().enumerate() {
                if n > 0 {
                    ui.add_space(8.0);
                }
                let (h, sub) = heading(kind);
                let icon = match kind {
                    Kind::Missing | Kind::ThirdParty => crate::glyphs::ph::WARNING,
                    Kind::Family => crate::glyphs::ph::SWAP,
                    Kind::Library => crate::glyphs::ph::FOLDER_OPEN,
                    Kind::Matched => crate::glyphs::ph::CHECK_CIRCLE,
                };
                ui.horizontal(|ui| {
                    let (r, _) = ui.allocate_exact_size(vec2(14.0, 14.0), egui::Sense::hover());
                    let c = if matches!(kind, Kind::Missing | Kind::ThirdParty) { Color32::from_rgb(0xe8, 0xa3, 0x3a) } else { look::text_dim() };
                    crate::glyphs::paint(ui.painter(), r, icon, 12.0, c);
                    ui.label(RichText::new(format!("{h} ({})", list.len())).strong());
                });
                ui.label(RichText::new(sub).size(11.0).color(look::text_dim()));
                ui.add_space(3.0);
                egui::Grid::new(("subst", n)).num_columns(3).spacing([16.0, 3.0]).min_col_width(120.0).show(ui, |ui| {
                    let mut last = usize::MAX;
                    for r in list {
                        ui.label(if r.track != last { RichText::new(&r.track_name) } else { RichText::new("") });
                        last = r.track;
                        ui.label(RichText::new(&r.logic).color(look::text()));
                        let right = match kind {
                            Kind::Missing => RichText::new("bypassed").italics().color(look::text_dim()),
                            Kind::ThirdParty if !r.instrument => RichText::new("kept for Logic").italics().color(look::text_dim()),
                            Kind::ThirdParty => RichText::new(format!("→ {}", r.studio)).color(look::text_dim()),
                            _ => RichText::new(format!("→ {}", r.studio)),
                        };
                        ui.label(right);
                        ui.end_row();
                    }
                });
            }
        });
    });
    ui.add_space(8.0);
    if !library {
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 3.0;
            ui.label(RichText::new("Have a Mac with Logic Pro’s sounds? Import its sound library and its Sampler instruments and loops play as in Logic:").size(11.0).color(look::text_dim()));
            if ui.link(RichText::new("Import Mac Sound Library…").size(11.0)).clicked() {
                *import = true;
            }
        });
        ui.add_space(6.0);
    }
    ui.label(RichText::new("You can see this list again with File ▸ Project Management ▸ Plug-in Substitutions…").size(11.0).color(look::text_dim()));
    ui.add_space(10.0);
    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
        if ui.add(egui::Button::new(RichText::new("OK").color(Color32::WHITE)).fill(look::accent()).min_size(vec2(72.0, 0.0))).clicked() {
            *close = true;
        }
    });
}

use egui::Color32;

#[cfg(test)]
mod tests {
    use super::*;

    fn code(mfr: &str, subtype: u32, version: u32) -> Option<UnitCode> {
        Some(UnitCode { mfr: mfr.into(), subtype, version })
    }

    #[test]
    fn effects_match_by_code_first() {
        // the slot shows "St-Delay": its code says Stereo Delay
        let s = Slot { shown: "St-Delay".into(), code: code("EMAG", 148, 0), exs: None, exs_name: None, patch: None };
        assert_eq!(logic_name(&s), "Stereo Delay");
        assert_eq!(resolve_effect(&s).0, Kind::Matched);
        // (a code wins over a misleading name)
        let s = Slot { shown: "Compressor".into(), code: code("EMAG", 199, 0), exs: None, exs_name: None, patch: None };
        assert_eq!(logic_name(&s), "Limiter");
        // no code: the name
        let s = Slot { shown: "Compressor".into(), code: None, exs: None, exs_name: None, patch: None };
        assert_eq!((logic_name(&s).as_str(), resolve_effect(&s).0), ("Compressor", Kind::Matched));
        // an Apple effect Studio lacks; a third party's
        let s = Slot { shown: "Nonesuch".into(), code: code("EMAG", 9999, 0), exs: None, exs_name: None, patch: None };
        assert_eq!(resolve_effect(&s).0, Kind::Missing);
        let s = Slot { shown: "Pro-Q 3".into(), code: code("FabF", 1, 0), exs: None, exs_name: None, patch: None };
        assert_eq!(resolve_effect(&s).0, Kind::ThirdParty);
    }

    #[test]
    fn instruments_match_by_code_then_family() {
        let s = Slot { shown: "E-Piano".into(), code: code("EMAG", 213, 0), exs: None, exs_name: None, patch: None };
        let (name, kind, _) = resolve_instrument(&s, "Classic Suitcase", None);
        assert_eq!((name.as_str(), kind), ("Vintage Electric Piano", Kind::Matched));
        let s = Slot { shown: "Piano".into(), code: code("CLEM", 1231968114, 4), exs: None, exs_name: None, patch: None };
        assert_eq!(resolve_instrument(&s, "Steinway", None).0, "Studio Piano");
        // an Apple instrument without a stand-in: the nearest family by its names
        let s = Slot { shown: "Mystery".into(), code: code("EMAG", 9998, 0), exs: None, exs_name: None, patch: None };
        let (name, kind, studio) = resolve_instrument(&s, "Evolving Pad", None);
        assert_eq!((name.as_str(), kind), ("Alchemy", Kind::Family));
        assert!(studio.contains("Synth pad"), "{studio}");
        // a Sampler: the library's samples when found, else the family of its instrument's name
        let s = Slot { shown: "Sampler".into(), code: code("CLEM", 1396788529, 0), exs: None, exs_name: None, patch: None };
        assert_eq!(resolve_instrument(&s, "Inst 1", Some(("Upright Bass", true))).1, Kind::Library);
        let (name, kind, _) = resolve_instrument(&s, "Inst 1", Some(("Upright Bass", false)));
        assert_eq!((name.as_str(), kind), ("Bass", Kind::Family));
        // a third party's instrument: a family stand-in, listed as third-party
        let s = Slot { shown: "Serum".into(), code: code("XfsX", 7, 0), exs: None, exs_name: None, patch: None };
        let (name, kind, _) = resolve_instrument(&s, "Big Lead", None);
        assert_eq!((name.as_str(), kind), ("Retro Synth", Kind::ThirdParty));
    }

    #[test]
    fn family_words() {
        assert_eq!(family_standin("Jazz Organ").0, "Vintage B3 Organ");
        assert_eq!(family_standin("Steinway Grand").0, "Piano");
        assert_eq!(family_standin("Studio Drum Kit").0, "Drum Kit Designer");
        let n = |pitch: u8, pos: u32| lg_core::events::Note { channel: 0, pitch, velocity: 100, pos, len: 120, muted: false };
        let beat: Vec<_> = (0..16).flat_map(|i| [n(42, i * 240), n([36, 38][i as usize % 2], i * 240)]).collect();
        assert!(looks_like_drums(&beat));
        let chords: Vec<_> = (0..16).map(|i| n([48, 52, 55, 60][i % 4], i as u32 * 240)).collect();
        assert!(!looks_like_drums(&chords));
        let bass: Vec<_> = (0..16).map(|i| n([36, 38, 40, 43][i % 4], i as u32 * 240)).collect();
        assert!(!looks_like_drums(&bass));
        assert_eq!(family_standin("Inst 6 Tough 808 Bass").0, "Bass");
        assert_eq!(family_standin("Inst 4 Modern 909").0, "Drum Kit Designer");
        assert_eq!(family_standin("Cello Ensemble").0, "Strings");
        assert_eq!(family_standin("Something").1, "Keyboard");
        assert!(has_instrument("Retro Synth") && has_instrument("Alchemy") && !has_instrument("Mystery Thing"));
        assert_eq!(engine_patch("Qwxz"), if lg_synth::patches::patch("Qwxz").is_some() { "Qwxz" } else { "Piano" });
    }

    #[test]
    fn the_notice_shows_only_when_something_plays_differently() {
        let row = |kind| Row { track: 0, track_name: "T".into(), logic: "X".into(), studio: "Y".into(), kind, instrument: false };
        assert!(!worth_showing(&[], false));
        assert!(!worth_showing(&[row(Kind::Matched), row(Kind::Matched)], false), "all Echoes' own: nothing to tell");
        assert!(worth_showing(&[row(Kind::Matched), row(Kind::Missing)], false));
        assert!(worth_showing(&[row(Kind::Family)], false));
        assert!(!worth_showing(&[row(Kind::Missing)], true), "never for a project made here");
    }

    #[test]
    fn sheet_groups_and_seen_list() {
        let r = |kind, logic: &str| Row { track: 0, track_name: "T".into(), logic: logic.into(), studio: String::new(), kind, instrument: false };
        let rows = vec![r(Kind::Matched, "Compressor"), r(Kind::Missing, "X"), r(Kind::Library, "Loop.caf")];
        let g = groups(&rows);
        assert_eq!(g.iter().map(|x| x.0).collect::<Vec<_>>(), vec![Kind::Missing, Kind::Library, Kind::Matched]);
        let (seen, t) = note_seen("", "/a.logicx");
        assert!(!seen);
        let (seen, t2) = note_seen(&t, "/a.logicx");
        assert!(seen && t2 == t);
        assert!(!note_seen(&t, "/b.logicx").0);
    }

    #[test]
    fn apple_loops_found_in_library() {
        let d = std::env::temp_dir().join(format!("lg-subst-{}", std::process::id()));
        let lib = d.join("Apple Loops/Pack");
        std::fs::create_dir_all(&lib).unwrap();
        std::fs::write(lib.join("Funk Beat 01.caf"), b"x").unwrap();
        let mut p = lg_core::project::Project::default();
        let mut t = lg_core::Track::new("Beat", lg_core::TrackKind::Audio);
        t.regions.push(lg_core::Region { name: "a".into(), start: 0, length: 1920, notes: Vec::new(), audio: Some(lg_core::project::AudioRef { file: d.join("missing/Funk Beat 01.caf"), seconds: 2.0 }), muted: false, source: None, origin: None, props: Default::default(), ext: Default::default() });
        p.tracks.push(t);
        let found = find_in_library(&mut p, &[d.join("Apple Loops")]);
        assert_eq!(found, vec![lib.join("Funk Beat 01.caf")]);
        assert_eq!(p.tracks[0].regions[0].audio.as_ref().unwrap().file, lib.join("Funk Beat 01.caf"));
        let _ = std::fs::remove_dir_all(&d);
    }
}
