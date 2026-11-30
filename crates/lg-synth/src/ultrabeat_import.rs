//! Ultrabeat's Import: kits whose sounds can be brought into the Assignment section.
//!
//! An import list holds the sounds of a Studio Ultrabeat setting, a Drum Synth setting (one
//! sound, converted to Ultrabeat's synthesis parameters) or a sampler instrument (SFZ, SoundFont
//! or EXS: only the zones inside C1 – C3 count, one sound per key, zones sharing a key become
//! the layers of one sound that plays oscillator 2 in Sample mode). A sound keeps a *reference*
//! to its audio (a file path, or `instrument#key`), never the audio itself; settings store the
//! reference (`ultrabeat::SPATH0`) and the window loads the audio again when the setting is
//! recalled (`load_ref`; a file that has moved asks to be located).

use std::path::{Path, PathBuf};

use crate::drum_synth as ds;
use crate::sampler::{Sampler, Zone};
use crate::ultrabeat::{self as ub, Cell, Init, Ultrabeat};

/// The folder Drum Synth settings are kept in (Logic's own location).
pub fn drum_synth_settings_dir() -> PathBuf {
    PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join("Music/Audio Music Apps/Plug-In Settings/Drum Synth")
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Ultrabeat,
    DrumSynth,
    Sampler,
}

/// One audio layer of an imported sound: mono samples and their rate.
#[derive(Clone)]
pub struct Layer {
    pub data: Vec<f32>,
    pub rate: f32,
}

#[derive(Clone)]
pub struct ImportSound {
    pub name: String,
    /// Where the sound sits in the source kit (0…24), when it has a place.
    pub slot: Option<usize>,
    /// The sound's parameter array (as `Ultrabeat::voice_params`).
    pub voice: [f32; 256],
    pub layers: Vec<Layer>,
    /// What a setting stores to find the audio again (empty: none).
    pub reference: String,
    /// The sound's 24 sequences (an Ultrabeat setting's; empty for the others).
    pub cells: Vec<Cell>,
}

pub struct ImportList {
    pub name: String,
    pub source: PathBuf,
    pub kind: Kind,
    pub sounds: Vec<ImportSound>,
}

/// The files the Import button offers.
pub const EXTENSIONS: &[&str] = &["sfz", "sf2", "exs", "txt", "pst"];

fn name_of(path: &Path) -> String {
    path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default()
}

/// A setting file's "id value" lines.
pub fn parse_setting(text: &str) -> Vec<(u32, f32)> {
    text.lines()
        .filter_map(|l| {
            let mut w = l.split_whitespace();
            Some((w.next()?.parse().ok()?, w.next()?.parse().ok()?))
        })
        .collect()
}

/// True when the pairs are an Ultrabeat setting (its sound parameters start at `VBASE`).
pub fn is_ultrabeat_setting(pairs: &[(u32, f32)]) -> bool {
    pairs.iter().any(|(id, _)| (ub::VBASE..ub::VBASE + 25 * ub::VSTRIDE).contains(id))
}

/// Opens a sampler instrument or a text setting for the import list.
pub fn open(path: &Path) -> Result<ImportList, String> {
    let ext = path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    match ext.as_str() {
        "sfz" | "sf2" | "exs" => {
            let s = open_sampler(path)?;
            Ok(sampler_list(&s, path))
        }
        "txt" => {
            let t = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
            let pairs = parse_setting(&t);
            if pairs.is_empty() {
                return Err("That file holds no setting".into());
            }
            Ok(from_pairs(&name_of(path), path, &pairs))
        }
        _ => Err("Ultrabeat can import settings and sampler instruments".into()),
    }
}

fn open_sampler(path: &Path) -> Result<Sampler, String> {
    let ext = path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    let r = match ext.as_str() {
        "sfz" => Sampler::from_sfz(path, 48000.0),
        "exs" => Sampler::from_exs(path, &[], 48000.0),
        "sf2" => {
            // a drum bank (128) when the font has one
            let (bank, prog) = crate::sampler::sf2_presets(path).ok().and_then(|l| l.iter().find(|p| p.0 == 128).or(l.first()).map(|p| (p.0, p.1))).unwrap_or((0, 0));
            Sampler::from_sf2(path, bank, prog, 48000.0)
        }
        _ => return Err("not a sampler instrument".into()),
    };
    r.map_err(|e| e.to_string())
}

/// An import list from a setting's parameters: an Ultrabeat setting (its sounds and
/// sequences) or a Drum Synth setting (one sound).
pub fn from_pairs(name: &str, source: &Path, pairs: &[(u32, f32)]) -> ImportList {
    if is_ultrabeat_setting(pairs) {
        let mut sounds = Vec::new();
        for v in 0..25usize {
            let mut a = ub::default_voice();
            let mut has = false;
            for &(id, x) in pairs {
                if (ub::VBASE..ub::VBASE + 25 * ub::VSTRIDE).contains(&id) && ((id - ub::VBASE) / ub::VSTRIDE) as usize == v {
                    let k = (id - ub::VBASE) % ub::VSTRIDE;
                    if let Some(s) = ub::vspec(k) {
                        a[k as usize] = x.clamp(s.min, s.max);
                        has = true;
                    }
                }
            }
            if !has {
                continue;
            }
            let nm = ub::unpack_text(&[a[ub::NAME0 as usize], a[ub::NAME0 as usize + 1], a[ub::NAME0 as usize + 2], a[ub::NAME0 as usize + 3]]);
            let mut cells = vec![Cell::default(); 24];
            for &(id, x) in pairs {
                if (ub::SEQ_BASE..ub::PAT_BASE).contains(&id) {
                    let r = (id - ub::SEQ_BASE) as usize;
                    let cell = r / 64;
                    if cell % 25 == v {
                        cells[cell / 25].set_word(r % 64, x);
                    }
                }
            }
            let reference = ub::unpack_text(&a[ub::SPATH0 as usize..(ub::SPATH0 + ub::SPATH_N) as usize]);
            sounds.push(ImportSound { name: if nm.is_empty() { format!("Sound {}", v + 1) } else { nm }, slot: Some(v), voice: a, layers: Vec::new(), reference, cells });
        }
        return ImportList { name: name.to_string(), source: source.to_path_buf(), kind: Kind::Ultrabeat, sounds };
    }
    let voice = drum_synth_voice(pairs);
    let nm = ds_sound(pairs).name;
    let shown = if name.is_empty() { nm.to_string() } else { name.to_string() };
    ImportList { name: shown.clone(), source: source.to_path_buf(), kind: Kind::DrumSynth, sounds: vec![ImportSound { name: shown, slot: None, voice, layers: Vec::new(), reference: String::new(), cells: Vec::new() }] }
}

// ---- Drum Synth -> Ultrabeat

fn ds_value(pairs: &[(u32, f32)], id: u32) -> f32 {
    pairs.iter().rev().find(|p| p.0 == id).map(|p| p.1).unwrap_or_else(|| ds::params().iter().find(|p| p.id == id).map(|p| p.default).unwrap_or(0.0))
}

fn ds_sound(pairs: &[(u32, f32)]) -> &'static ds::Sound {
    let i = ds_value(pairs, ds::SOUND).round().max(0.0) as usize;
    &ds::SOUNDS[i.min(ds::SOUNDS.len() - 1)]
}

fn env_x(seconds: f32) -> f32 {
    ((seconds.max(0.001) / 0.001).ln() / (10.0f32 / 0.001).ln()).clamp(0.0, 1.0)
}

fn db_of(x: f32) -> f32 {
    (20.0 * x.max(1e-3).log10()).clamp(-60.0, 0.0)
}

/// A Drum Synth setting (its parameters) as an Ultrabeat sound: the model decides which Init
/// recipe it starts from, then Pitch, Decay, Tone and the sound's own controls set Ultrabeat's
/// oscillators, noise generator, filter, distortion and envelopes.
pub fn drum_synth_voice(pairs: &[(u32, f32)]) -> [f32; 256] {
    use ds::Model;
    let s = ds_sound(pairs);
    let g = |id: u32| {
        // a control the sound type doesn't show stays at 0, as in the engine
        if id >= ds::ATTACK && !s.controls.contains(&id) { 0.0 } else { ds_value(pairs, id) }
    };
    let (pitch, decay, tone) = (ds_value(pairs, ds::PITCH), ds_value(pairs, ds::DECAY), ds_value(pairs, ds::TONE));
    let kind = match s.model {
        Model::Kick => Init::Kick,
        Model::Snare | Model::Rim => Init::Snare,
        Model::Clap => Init::Clap,
        Model::Tom => Init::Tom,
        Model::Perc => Init::Standard,
        Model::Metal => Init::Bell,
        Model::Hat | Model::OpenHat | Model::Shaker => Init::Hihat,
        Model::Cymbal => Init::Cymbal,
    };
    let mut a = ub::recipe_array(kind);
    let env4_decay = (ub::ENV0 + 24 + 2) as usize;
    let env1_decay = (ub::ENV0 + 2) as usize;
    let set = |a: &mut [f32; 256], k: u32, x: f32| a[k as usize] = x;
    let tot = |sec: f32| env_x(sec);
    match s.model {
        Model::Kick => {
            set(&mut a, ub::O1_PITCH, -24.0 + pitch);
            a[env4_decay] = tot(0.08 + decay * 1.2 * (0.5 + g(ds::BODY)));
            a[env1_decay] = tot(0.01 + 0.04 * g(ds::SWEEP));
            a[ub::mod_k(ub::T_O1_PITCH, 1) as usize] = 0.1 + 0.5 * g(ds::SWEEP);
            set(&mut a, ub::O1_SAT, (g(ds::SHAPE) * 0.6 + g(ds::SATURATION) * 0.4).min(1.0));
            set(&mut a, ub::D_MODE, 2.0);
            set(&mut a, ub::D_DRIVE, (g(ds::SATURATION) * 0.6 + g(ds::PUNCH) * 0.1).min(1.0));
            // the beater click
            if g(ds::SNAP) > 0.05 || g(ds::NOISE) > 0.05 {
                set(&mut a, ub::NZ_ON, 1.0);
                set(&mut a, ub::NZ_TYPE, 1.0);
                set(&mut a, ub::NZ_CUT, 0.7);
                set(&mut a, ub::NZ_VOL, db_of(g(ds::SNAP) * 0.4 + g(ds::NOISE) * 0.25));
            }
            set(&mut a, ub::F_CUT, 0.5 + tone * 0.5);
        }
        Model::Snare | Model::Rim => {
            let base = if s.model == Model::Rim { 14.0 } else { -8.0 };
            set(&mut a, ub::O1_PITCH, base + pitch + (g(ds::SIZE) - 0.5) * -8.0);
            a[env1_decay] = tot(0.02 + 0.2 * decay);
            a[env4_decay] = tot(0.05 + decay * 0.5);
            set(&mut a, ub::NZ_ON, 1.0);
            set(&mut a, ub::NZ_TYPE, 1.0);
            set(&mut a, ub::NZ_CUT, 0.3 + g(ds::TENSION) * 0.5);
            set(&mut a, ub::NZ_VOL, db_of(g(ds::NOISE).max(0.05) * if s.model == Model::Rim { 0.3 } else { 1.0 }));
            set(&mut a, ub::NZ_DIRT, g(ds::DIRT));
            if g(ds::CRUSH) > 0.1 {
                set(&mut a, ub::D_MODE, 1.0);
                set(&mut a, ub::D_DRIVE, g(ds::CRUSH));
            }
        }
        Model::Clap => {
            set(&mut a, ub::NZ_CUT, 0.35 + tone * 0.5);
            set(&mut a, ub::NZ_RES, g(ds::TENSION) * 0.5);
            set(&mut a, ub::NZ_DIRT, g(ds::DIRT).max(g(ds::CYCLES) * 0.3));
            a[env4_decay] = tot(0.05 + decay * 0.45);
            if g(ds::CRUSH) > 0.1 {
                set(&mut a, ub::D_MODE, 1.0);
                set(&mut a, ub::D_DRIVE, g(ds::CRUSH));
            }
        }
        Model::Tom => {
            set(&mut a, ub::O1_PITCH, -14.0 + pitch);
            a[env1_decay] = tot(0.05 + 0.4 * decay);
            a[env4_decay] = tot(0.08 + decay * 1.0 * (0.5 + g(ds::BODY)));
            set(&mut a, ub::O1_SAT, g(ds::MATERIAL) * 0.4);
        }
        Model::Perc | Model::Metal => {
            // modelled string (Material, Tension) with a bell-ish ring
            set(&mut a, ub::O1_ON, 0.0);
            set(&mut a, ub::O2_ON, 1.0);
            set(&mut a, ub::O2_MODE, 2.0);
            set(&mut a, ub::O2_PITCH, pitch + (tone - 0.5) * 12.0 - 4.0);
            set(&mut a, ub::M_STIFF, g(ds::MATERIAL));
            set(&mut a, ub::M_LOSS, (1.0 - decay).clamp(0.0, 1.0));
            set(&mut a, ub::M_RES, 0.4 + 0.5 * g(ds::HARMONIC).max(g(ds::TENSION)));
            if s.model == Model::Metal {
                set(&mut a, ub::O1_ON, 1.0);
                set(&mut a, ub::O1_MODE, 1.0);
                set(&mut a, ub::O1_PITCH, pitch + 5.0);
                set(&mut a, ub::O1_FM, 0.2 + g(ds::DISSONANCE) * 0.5);
                set(&mut a, ub::RM_ON, 1.0);
            }
            if g(ds::SNAP) > 0.05 || g(ds::NOISE) > 0.05 {
                set(&mut a, ub::NZ_ON, 1.0);
                set(&mut a, ub::NZ_TYPE, 1.0);
                set(&mut a, ub::NZ_CUT, 0.6);
                set(&mut a, ub::NZ_VOL, db_of(g(ds::SNAP).max(g(ds::NOISE)) * 0.4));
            }
            a[env4_decay] = tot(0.05 + decay * 1.5);
        }
        Model::Hat | Model::OpenHat | Model::Shaker => {
            set(&mut a, ub::NZ_CUT, 0.45 + tone * 0.4);
            set(&mut a, ub::NZ_DIRT, (g(ds::METALLIC) * 0.4 + g(ds::DIRT)).min(1.0));
            a[env4_decay] = tot(0.02 + decay * if s.model == Model::OpenHat { 1.2 } else { 0.5 });
            set(&mut a, ub::F_CUT, 0.4 + tone * 0.4);
            if g(ds::CRUSH) > 0.1 {
                set(&mut a, ub::D_MODE, 1.0);
                set(&mut a, ub::D_DRIVE, g(ds::CRUSH));
            }
        }
        Model::Cymbal => {
            set(&mut a, ub::O1_PITCH, 10.0 + pitch);
            set(&mut a, ub::O2_PITCH, 17.3 + pitch);
            set(&mut a, ub::O1_FM, 0.5 + g(ds::METALLIC) * 0.4);
            set(&mut a, ub::NZ_CUT, 0.5 + tone * 0.3);
            a[env4_decay] = tot(0.2 + decay * 2.5);
        }
    }
    // volume
    set(&mut a, ub::VOICE_VOL, ds_value(pairs, ds::VOLUME).clamp(-60.0, 6.0));
    let nm = s.name;
    for (q, x) in Ultrabeat::name_pairs(0, nm).into_iter().enumerate() {
        a[ub::NAME0 as usize + q] = x.1;
    }
    a
}

/// The Drum Synth parameters from a Logic float block (a .pst Drum Synth setting): the
/// parameter number is the index.
pub fn pairs_from_floats(f: &[f32]) -> Vec<(u32, f32)> {
    f.iter().take(32).enumerate().map(|(i, v)| (i as u32, *v)).collect()
}

// ---- sampler instruments

fn zone_frames(z: &Zone) -> usize {
    z.sample.ch.first().map(|c| c.len()).unwrap_or(0)
}

fn zone_layer(z: &Zone) -> Layer {
    let total = zone_frames(z);
    let end = if z.end > z.start && z.end <= total { z.end } else { total };
    let start = z.start.min(end);
    let n = z.sample.ch.len().max(1);
    let data: Vec<f32> = (start..end).map(|i| z.sample.ch.iter().map(|c| c.at(i)).sum::<f32>() / n as f32).collect();
    Layer { data, rate: if z.rate > 0.0 { z.rate } else { z.sample.rate } }
}

/// The path text a setting stores: under the home folder it starts with `~`.
pub fn shorten(p: &Path) -> String {
    let home = PathBuf::from(std::env::var_os("HOME").unwrap_or_default());
    match p.strip_prefix(&home) {
        Ok(rest) if !home.as_os_str().is_empty() => format!("~/{}", rest.display()),
        _ => p.display().to_string(),
    }
}

fn expand(s: &str) -> PathBuf {
    match s.strip_prefix("~/") {
        Some(rest) => PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(rest),
        None => PathBuf::from(s),
    }
}

/// The reference text for a file (empty when it doesn't fit in a setting).
pub fn file_reference(p: &Path) -> String {
    let r = shorten(p);
    if r.len() <= ub::SPATH_N as usize * 3 { r } else { String::new() }
}

/// First note of the range Ultrabeat takes from a sampler instrument (C1), and the last (C3).
pub const FIRST_KEY: u8 = 36;
pub const LAST_KEY: u8 = 60;

/// The sounds a sampler instrument gives Ultrabeat: one per key from C1 to C3 that has zones;
/// the zones on that key (lowest velocity first) become its sample layers. Zones outside the
/// range are ignored, and there are never more than 25 sounds.
pub fn sampler_list(s: &Sampler, source: &Path) -> ImportList {
    let mut sounds = Vec::new();
    for note in FIRST_KEY..=LAST_KEY {
        let mut zs: Vec<&Zone> = s.zones().iter().filter(|z| z.lokey <= note && z.hikey >= note && z.trigger == crate::sampler::Trigger::Attack && zone_frames(z) > 1).collect();
        if zs.is_empty() {
            continue;
        }
        zs.sort_by_key(|z| (z.lovel, z.hivel));
        zs.dedup_by_key(|z| (z.lovel, z.hivel));
        let slot = (note - FIRST_KEY) as usize;
        let layers: Vec<Layer> = zs.iter().map(|z| zone_layer(z)).collect();
        let z0 = zs[0];
        let mut a = ub::recipe_array(Init::Sample);
        a[ub::O2_PITCH as usize] = (z0.tune_cents / 100.0).clamp(-48.0, 48.0);
        a[ub::O2_VOL as usize] = db_of(z0.gain.max(0.001).min(1.0));
        a[ub::S_REV as usize] = if z0.reverse { 1.0 } else { 0.0 };
        let dur = layers.iter().map(|l| l.data.len() as f32 / l.rate.max(1.0)).fold(0.0f32, f32::max);
        a[(ub::ENV0 + 24 + 2) as usize] = (env_x(dur) + 0.05).min(1.0);
        a[ub::S_LMIN as usize] = 0.0;
        a[ub::S_LMAX as usize] = 1.0;
        let key_name = crate::sampler_doc::note_name(note);
        let name = key_name.clone();
        for (q, x) in Ultrabeat::name_pairs(0, &name).into_iter().enumerate() {
            a[ub::NAME0 as usize + q] = x.1;
        }
        let r = format!("{}#{}", shorten(source), note);
        let reference = if r.len() <= ub::SPATH_N as usize * 3 { r } else { String::new() };
        let w = ub::pack_text(&reference, ub::SPATH_N as usize);
        for q in 0..ub::SPATH_N as usize {
            a[ub::SPATH0 as usize + q] = w[q];
        }
        sounds.push(ImportSound { name, slot: Some(slot), voice: a, layers, reference, cells: Vec::new() });
    }
    ImportList { name: name_of(source), source: source.to_path_buf(), kind: Kind::Sampler, sounds }
}

// ---- the General MIDI kit

/// The General MIDI drum map on Ultrabeat's 24 keys (C1 = kick, C#1 = side stick, D1 = snare, …
/// B2 = ride 2) with the 25th sound chromatic, as a ready-made setting (Studio's own sounds).
pub fn gm_kit() -> ImportList {
    let hat = |decay: f32| {
        let mut a = ub::recipe_array(Init::Hihat);
        a[(ub::ENV0 + 24 + 2) as usize] = decay;
        a
    };
    let tom = |pitch: f32| {
        let mut a = ub::recipe_array(Init::Tom);
        a[ub::O1_PITCH as usize] = pitch;
        a
    };
    let cym = |decay: f32, pitch: f32| {
        let mut a = ub::recipe_array(Init::Cymbal);
        a[(ub::ENV0 + 24 + 2) as usize] = decay;
        a[ub::O1_PITCH as usize] += pitch;
        a
    };
    let mut kit: Vec<(&str, [f32; 256])> = vec![
        ("Kick", ub::recipe_array(Init::Kick)),
        ("Side Stick", {
            let mut a = ub::recipe_array(Init::Clap);
            a[(ub::ENV0 + 24 + 2) as usize] = 0.2;
            a
        }),
        ("Snare", ub::recipe_array(Init::Snare)),
        ("Hand Clap", ub::recipe_array(Init::Clap)),
        ("Snare 2", ub::recipe_array(Init::SnareKw)),
        ("Low Floor Tom", tom(-20.0)),
        ("Closed Hi-Hat", hat(0.25)),
        ("High Floor Tom", tom(-17.0)),
        ("Pedal Hi-Hat", hat(0.18)),
        ("Low Tom", tom(-14.0)),
        ("Open Hi-Hat", hat(0.62)),
        ("Low-Mid Tom", tom(-11.0)),
        ("Hi-Mid Tom", tom(-8.0)),
        ("Crash Cymbal 1", cym(0.78, 0.0)),
        ("High Tom", tom(-5.0)),
        ("Ride Cymbal 1", cym(0.7, 4.0)),
        ("Chinese Cymbal", cym(0.74, 2.0)),
        ("Ride Bell", ub::recipe_array(Init::Bell)),
        ("Tambourine", hat(0.4)),
        ("Splash Cymbal", cym(0.55, 6.0)),
        ("Cowbell", ub::recipe_array(Init::Bell)),
        ("Crash Cymbal 2", cym(0.76, 3.0)),
        ("Vibraslap", ub::recipe_array(Init::Clap)),
        ("Ride Cymbal 2", cym(0.68, 5.0)),
    ];
    kit.push(("Chromatic", ub::recipe_array(Init::Standard)));
    let sounds = kit
        .into_iter()
        .enumerate()
        .map(|(slot, (name, mut a))| {
            for (q, x) in Ultrabeat::name_pairs(0, name).into_iter().enumerate() {
                a[ub::NAME0 as usize + q] = x.1;
            }
            ImportSound { name: name.to_string(), slot: Some(slot), voice: a, layers: Vec::new(), reference: String::new(), cells: Vec::new() }
        })
        .collect();
    ImportList { name: "General MIDI Kit".into(), source: PathBuf::new(), kind: Kind::Ultrabeat, sounds }
}

// ---- references

pub enum LoadError {
    /// The file (or the instrument) isn't where the reference says: ask the user to locate it.
    Missing(PathBuf),
    Bad(String),
}

/// What a reference loads: the layers and a name.
pub struct Loaded {
    pub layers: Vec<Layer>,
    pub name: String,
}

pub fn mono_of(au: &crate::wav::Audio) -> Layer {
    let mut mono = vec![0.0f32; au.frames()];
    for ch in &au.channels {
        for (m, x) in mono.iter_mut().zip(ch) {
            *m += x / au.channels.len() as f32;
        }
    }
    Layer { data: mono, rate: au.rate as f32 }
}

/// Loads the audio a reference names: an audio file, or `instrument#key` (the key's layers).
pub fn load_ref(reference: &str) -> Result<Loaded, LoadError> {
    if let Some((inst, key)) = reference.rsplit_once('#') {
        let path = expand(inst);
        if !path.is_file() {
            return Err(LoadError::Missing(path));
        }
        let note: u8 = key.trim().parse().map_err(|_| LoadError::Bad("bad sample reference".into()))?;
        let s = open_sampler(&path).map_err(LoadError::Bad)?;
        let list = sampler_list(&s, &path);
        let snd = list.sounds.into_iter().find(|x| x.slot == Some((note.saturating_sub(FIRST_KEY)) as usize)).ok_or_else(|| LoadError::Bad("that key has no zones any more".into()))?;
        return Ok(Loaded { layers: snd.layers, name: snd.name });
    }
    let path = expand(reference);
    if !path.is_file() {
        return Err(LoadError::Missing(path));
    }
    let au = crate::wav::read_audio(&path).map_err(|e| LoadError::Bad(e.to_string()))?;
    let name = path.file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    Ok(Loaded { layers: vec![mono_of(&au)], name })
}

// ---- bringing sounds in

/// The parameter changes that put an import-list sound into sound `v` of the kit: its synthesis
/// parameters (the mixer stays unless `keep_mixer` is false), with its sequences when
/// `with_seq`.
pub fn import_pairs(u: &Ultrabeat, v: usize, s: &ImportSound, with_seq: bool, keep_mixer: bool) -> Vec<(u32, f32)> {
    let mut out = Ultrabeat::assign_pairs(v, &s.voice, keep_mixer);
    if with_seq {
        for (p, c) in s.cells.iter().enumerate().take(24) {
            out.extend(u.cell_pairs(p, v, c));
        }
    }
    out
}

/// Gives sound `v` the audio layers of an imported sound (after its parameters were set).
pub fn attach_layers(u: &mut Ultrabeat, v: usize, s: &ImportSound) {
    if s.layers.is_empty() {
        return;
    }
    u.set_layers(v, s.layers.iter().map(|l| (l.data.clone(), l.rate)).collect(), &s.name, &s.reference);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ultrabeat::vid;

    #[test]
    fn drum_synth_kick_becomes_a_kick_sound() {
        let mut pairs = ds::defaults_of(0);
        pairs.push((ds::PITCH, 3.0));
        let a = drum_synth_voice(&pairs);
        assert_eq!(a[ub::O1_PITCH as usize], -21.0);
        assert_eq!(a[ub::D_MODE as usize], 2.0);
    }

    #[test]
    fn drum_synth_models_map_to_different_sounds() {
        let kick = drum_synth_voice(&ds::defaults_of(0));
        let hat = drum_synth_voice(&ds::defaults_of(15));
        let perc = drum_synth_voice(&ds::defaults_of(12));
        assert_eq!(hat[ub::O1_ON as usize], 0.0);
        assert_eq!(perc[ub::O2_MODE as usize], 2.0);
        assert_eq!(kick[ub::O1_ON as usize], 1.0);
        assert_eq!(hat[ub::NZ_ON as usize], 1.0);
    }

    #[test]
    fn setting_text_round_trips_through_an_import_list() {
        let u = Ultrabeat::new(48000.0);
        let text: String = (0..25).flat_map(|v| ub::vspecs().iter().map(move |s| (v, s.k))).map(|(v, k)| format!("{} {}\n", vid(v, k), u.vparam(v, k))).collect();
        let list = from_pairs("t", Path::new("t.txt"), &parse_setting(&text));
        assert_eq!(list.kind, Kind::Ultrabeat);
        assert_eq!(list.sounds.len(), 25);
        assert_eq!(list.sounds[0].name, "Kick 1");
    }

    #[test]
    fn references_survive_the_parameter_words() {
        let r = "~/Music/Samples/kick one.wav#40";
        let mut u = Ultrabeat::new(48000.0);
        for (id, x) in Ultrabeat::ref_pairs(3, r) {
            lg_dsp::Plugin::set(&mut u, id, x);
        }
        assert_eq!(u.sample_ref(3), r);
        let p = u.take_pending_loads();
        assert_eq!(p, vec![(3, r.to_string())]);
        assert!(u.take_pending_loads().is_empty());
    }

    #[test]
    fn the_gm_kit_follows_the_general_midi_map() {
        let l = gm_kit();
        assert_eq!(l.sounds.len(), 25);
        // note 37 = side stick, 38 = snare, 42 = closed hi-hat, 46 = open hi-hat, 51 = ride
        for (note, name) in [(37u8, "Side Stick"), (38, "Snare"), (42, "Closed Hi-Hat"), (46, "Open Hi-Hat"), (51, "Ride Cymbal 1")] {
            assert_eq!(l.sounds[(note - 36) as usize].name, name);
        }
    }

    #[test]
    fn the_tutorial_kit_has_the_designed_sounds() {
        let u = Ultrabeat::new(48000.0);
        assert_eq!(u.voice_name(1), "Kick 2");
        assert_eq!(u.vparam(1, ub::EQ1_ON), 1.0);
        assert_eq!(u.vparam(1, ub::EQ2_ON), 1.0);
        assert_eq!(u.voice_name(5), "Snare 2 FM");
        assert_eq!(u.vparam(5, ub::O1_MODE), 1.0);
        assert_eq!(u.voice_name(8), "Snare 5-KW");
        assert_eq!(u.vparam(12, ub::O2_MODE), 2.0);
        assert_eq!(u.vparam(13, ub::O2_MODE), 2.0);
        assert_eq!(u.vparam(13, ub::O1_MODE), 1.0);
    }

    #[test]
    fn a_missing_file_asks_to_be_located() {
        assert!(matches!(load_ref("/nonexistent/dir/a.wav"), Err(LoadError::Missing(_))));
    }

    // ---- engine pieces the import and the oscillators rely on

    fn render_hit(u: &mut Ultrabeat, note: u8, vel: u8, n: usize) -> Vec<f32> {
        use lg_dsp::Instrument;
        u.note_on(note, vel);
        let (mut l, mut r) = (vec![0.0f32; n], vec![0.0f32; n]);
        for c in 0..n / 256 {
            u.render(&mut l[c * 256..(c + 1) * 256], &mut r[c * 256..(c + 1) * 256]);
        }
        l
    }

    #[test]
    fn basic_waveforms_and_pulse_width() {
        use crate::ultrabeat_dsp::base_wave;
        assert!((base_wave(0.25, 1, 0.0) - 1.0).abs() < 1e-5, "triangle peaks at a quarter");
        assert!(base_wave(0.5, 1, 0.0).abs() < 1e-5 && (base_wave(0.75, 1, 0.0) + 1.0).abs() < 1e-5);
        assert!((base_wave(0.1, 2, 0.0) - 0.8).abs() < 1e-5, "sawtooth falls");
        let high = |pw: f32| (0..1000).filter(|i| base_wave(*i as f32 / 1000.0, 3, pw) > 0.0).count() as f32 / 1000.0;
        assert!((high(0.0) - 0.5).abs() < 0.01, "square");
        assert!(high(0.5) < 0.3 && high(1.0) < 0.06, "the pulse thins smoothly: {} {}", high(0.5), high(1.0));
        let mean = |pw: f32| (0..1000).map(|i| base_wave(i as f32 / 1000.0, 3, pw)).sum::<f32>() / 1000.0;
        assert!(mean(1.0).abs() < 0.05, "no DC offset");
    }

    #[test]
    fn the_pulse_width_changes_the_sound() {
        use lg_dsp::Plugin;
        let run = |wave: f32, pw: f32| {
            let mut u = Ultrabeat::new(48000.0);
            u.set(ub::G_SEQ_ON, 0.0);
            u.set(vid(0, ub::O1_WAVE), wave);
            u.set(vid(0, ub::O1_PW), pw);
            render_hit(&mut u, 36, 100, 4096)
        };
        let sq = run(3.0, 0.0);
        let thin = run(3.0, 1.0);
        let tri = run(1.0, 0.0);
        let diff = |a: &[f32], b: &[f32]| a.iter().zip(b).map(|(x, y)| (x - y).abs()).sum::<f32>();
        assert!(diff(&sq, &thin) > 1.0 && diff(&sq, &tri) > 1.0);
    }

    #[test]
    fn velocity_picks_the_sample_layer() {
        use lg_dsp::Plugin;
        let mut u = Ultrabeat::new(48000.0);
        u.set_layers(0, vec![(vec![0.5; 100], 48000.0), (vec![0.5; 100], 48000.0), (vec![0.5; 100], 48000.0)], "x", "");
        assert_eq!(u.layer_for(0, 0.0), 0);
        assert_eq!(u.layer_for(0, 1.0), 2);
        assert_eq!(u.layer_for(0, 0.5), 1);
        // the green slider (min) at the top layer and the blue one (max) at the bottom invert it
        u.set(vid(0, ub::S_LMIN), 1.0);
        u.set(vid(0, ub::S_LMAX), 0.0);
        assert_eq!(u.layer_for(0, 0.0), 2);
        assert_eq!(u.layer_for(0, 1.0), 0);
    }

    #[test]
    fn the_band_pass_has_six_or_twelve_db_on_each_side() {
        use lg_dsp::Plugin;
        let run = |slope: f32| {
            let mut u = Ultrabeat::new(48000.0);
            u.set(ub::G_SEQ_ON, 0.0);
            for (k, x) in [(ub::O1_ON, 0.0), (ub::NZ_ON, 1.0), (ub::NZ_TYPE, 3.0), (ub::F_ON, 1.0), (ub::F_TYPE, 2.0), (ub::F_CUT, 0.45), (ub::F_RES, 0.0), (ub::F_SLOPE, slope)] {
                u.set(vid(0, k), x);
            }
            let x = render_hit(&mut u, 36, 110, 9600);
            let hf: f32 = x.windows(2).map(|w| (w[1] - w[0]).powi(2)).sum();
            let lf: f32 = x.iter().map(|v| v * v).sum();
            hf / lf.max(1e-9)
        };
        assert!(run(1.0) < run(0.0), "12 dB per side rolls off the top faster than 6 dB: {} {}", run(1.0), run(0.0));
    }
}
