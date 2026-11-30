//! Logic's legacy GarageBand instruments (the Option-click Legacy submenu): Bass, Drum Kits,
//! Guitar, Horns, Piano, Strings, Tuned Percussion, Voice and Woodwind. Each is a light front
//! with Logic's few sliders — Volume, Filter Cutoff, Attack (Horns, Strings, Voice, Woodwind) and
//! Release — over one of Studio's own engines, which makes the sound. Filter Cutoff is a
//! low-pass over the output (low: dark, high: bright); Attack and Release set the engine's own
//! attack and release times (Drum Kits, whose hits have no release, fade once every key is up).
//! Which of the engine's sounds plays is the Sound pop-up under Extended Parameters (in Logic the
//! setting chooses it).

use lg_dsp::{Instrument, Param, Plugin, Unit};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Bass,
    DrumKits,
    Guitar,
    Horns,
    Piano,
    Strings,
    TunedPercussion,
    Voice,
    Woodwind,
    TonewheelOrgan,
}

pub const KINDS: &[(&str, Kind)] = &[
    ("Legacy Bass", Kind::Bass),
    ("Legacy Drum Kits", Kind::DrumKits),
    ("Legacy Guitar", Kind::Guitar),
    ("Legacy Horns", Kind::Horns),
    ("Legacy Piano", Kind::Piano),
    ("Legacy Strings", Kind::Strings),
    ("Legacy Tuned Percussion", Kind::TunedPercussion),
    ("Legacy Voice", Kind::Voice),
    ("Legacy Woodwind", Kind::Woodwind),
    ("Legacy Tonewheel Organ", Kind::TonewheelOrgan),
];

/// The name Logic's Legacy submenu shows ("Bass"); the plug-in itself is stored as "Legacy Bass"
/// so the plain names keep resolving to Studio's own instruments (Studio Bass, Ensemble …).
pub fn shown(name: &str) -> &str {
    name.strip_prefix("Legacy ").unwrap_or(name)
}

pub fn kind_of(name: &str) -> Option<Kind> {
    KINDS.iter().find(|k| k.0 == name.trim()).map(|k| k.1)
}

pub const VOLUME: u32 = 0;
pub const CUTOFF: u32 = 1;
pub const ATTACK: u32 = 2;
pub const RELEASE: u32 = 3;
pub const SOUND: u32 = 4;

/// The engine a sound plays on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Engine {
    Bass,
    Drums,
    /// The orchestral and Latin kits (legacy_kits.rs).
    Percussion,
    Plucks,
    Piano,
    Ensemble,
    Organ,
}

use Engine as E;

/// Every kind's sounds: (name shown, engine, the engine's model or kit number).
fn table(k: Kind) -> &'static [(&'static str, Engine, u8)] {
    match k {
        Kind::Bass => &[("Finger", E::Bass, 0), ("Pick", E::Bass, 1), ("Slap", E::Bass, 2), ("Upright", E::Bass, 3), ("Fretless", E::Bass, 4), ("Muted", E::Bass, 5), ("Vintage Flatwound", E::Bass, 6)],
        Kind::DrumKits => &[
            ("Studio Kit", E::Drums, 0),
            ("Vintage Kit", E::Drums, 1),
            ("Heavy Kit", E::Drums, 2),
            ("Brush Kit", E::Drums, 3),
            ("Analog 808", E::Drums, 4),
            ("Analog 909", E::Drums, 5),
            ("Electronic Pop", E::Drums, 6),
            ("Orchestral Kit", E::Percussion, 0),
            ("Latin Kit", E::Percussion, 1),
        ],
        Kind::Guitar => &[("Steel Acoustic", E::Plucks, 0), ("Nylon Classical", E::Plucks, 1), ("Clean Electric", E::Plucks, 2), ("Muted Electric", E::Plucks, 3)],
        Kind::Horns => &[("Brass Section", E::Ensemble, 3), ("Synth Brass", E::Ensemble, 4), ("Trumpet", E::Ensemble, 19), ("Trombone", E::Ensemble, 20), ("French Horn", E::Ensemble, 21), ("Tuba", E::Ensemble, 22)],
        Kind::Piano => &[
            ("Concert Grand", E::Piano, 0),
            ("Jazz Grand", E::Piano, 1),
            ("Studio Upright", E::Piano, 2),
            ("Felt Piano", E::Piano, 3),
            ("Honky-Tonk", E::Piano, 4),
            ("Old Upright", E::Piano, 5),
            ("Accordion", E::Ensemble, 26),
            ("Harmonium", E::Ensemble, 14),
            ("Harpsichord", E::Plucks, 5),
            ("Warm Pad", E::Ensemble, 5),
            ("Bright Pad", E::Ensemble, 6),
        ],
        Kind::Strings => &[
            ("Strings Section", E::Ensemble, 0),
            ("Chamber Strings", E::Ensemble, 1),
            ("Synth Strings", E::Ensemble, 2),
            ("Tape Strings", E::Ensemble, 11),
            ("Violin", E::Ensemble, 23),
            ("Viola", E::Ensemble, 24),
            ("Cello", E::Ensemble, 25),
            ("Harp", E::Plucks, 4),
            ("Sitar", E::Plucks, 19),
            ("Koto", E::Plucks, 6),
            ("Zither", E::Plucks, 20),
        ],
        Kind::TunedPercussion => &[
            ("Vibraphone", E::Plucks, 8),
            ("Marimba", E::Plucks, 9),
            ("Xylophone", E::Plucks, 10),
            ("Glockenspiel", E::Plucks, 11),
            ("Celesta", E::Plucks, 12),
            ("Music Box", E::Plucks, 13),
            ("Tubular Bells", E::Plucks, 14),
            ("Kalimba", E::Plucks, 15),
            ("Steel Drum", E::Plucks, 16),
            ("Timpani", E::Plucks, 18),
        ],
        Kind::Voice => &[("Choir Aah", E::Ensemble, 7), ("Choir Ooh", E::Ensemble, 8)],
        Kind::Woodwind => &[("Flute", E::Ensemble, 9), ("Reed (Clarinet/Sax)", E::Ensemble, 10), ("Pan Flute", E::Ensemble, 27), ("Shakuhachi", E::Ensemble, 28), ("Bansuri", E::Ensemble, 29)],
        Kind::TonewheelOrgan => &[("Tonewheel B3", E::Organ, 0), ("Transistor Combo Organ", E::Ensemble, 30), ("Electronic Spinet Organ", E::Ensemble, 32), ("Reed Organ", E::Ensemble, 31)],
    }
}

/// The kind's sounds: the names shown and the engine's model (or kit) numbers.
pub fn sounds(k: Kind) -> (&'static [&'static str], &'static [u8]) {
    use std::sync::OnceLock;
    static ALL: OnceLock<Vec<(Vec<&'static str>, Vec<u8>)>> = OnceLock::new();
    let all = ALL.get_or_init(|| KINDS.iter().map(|(_, k)| (table(*k).iter().map(|x| x.0).collect(), table(*k).iter().map(|x| x.2).collect())).collect());
    let e = &all[KINDS.iter().position(|x| x.1 == k).unwrap_or(0)];
    (&e.0, &e.1)
}

/// The engine sound `i` of a kind plays on.
pub fn engine_of(k: Kind, i: usize) -> Engine {
    let t = table(k);
    t.get(i).or(t.first()).map(|x| x.1).unwrap_or(E::Ensemble)
}

fn make(e: Engine, rate: f32) -> Box<dyn Instrument> {
    match e {
        E::Bass => Box::new(crate::bass::StudioBass::new(rate)),
        E::Drums => Box::new(crate::drums::StudioDrumKit::new(rate)),
        E::Percussion => Box::new(crate::legacy_kits::LegacyPercussion::new(rate)),
        E::Plucks => Box::new(crate::pluck::StudioPlucks::new(rate)),
        E::Piano => Box::new(crate::piano::StudioPiano::new(rate)),
        E::Ensemble => Box::new(crate::ensemble::StudioEnsemble::new(rate)),
        E::Organ => Box::new(crate::organ::TonewheelB3::new(rate)),
    }
}

pub fn has_attack(k: Kind) -> bool {
    matches!(k, Kind::Horns | Kind::Strings | Kind::Voice | Kind::Woodwind)
}

/// The kind's parameters, in the window's order (Sound last: an extended parameter).
pub fn params_of(k: Kind) -> &'static [Param] {
    use std::sync::OnceLock;
    static ALL: OnceLock<Vec<Vec<Param>>> = OnceLock::new();
    let all = ALL.get_or_init(|| {
        KINDS
            .iter()
            .map(|(_, k)| {
                let mut v = vec![Param::new(VOLUME, "Volume", 0.0, 1.0, 0.8, Unit::Ratio), Param::new(CUTOFF, "Filter Cutoff", 0.0, 1.0, 1.0, Unit::Ratio)];
                if has_attack(*k) {
                    v.push(Param::new(ATTACK, "Attack", 0.0, 1.0, 0.1, Unit::Ratio));
                }
                v.push(Param::new(RELEASE, "Release", 0.0, 1.0, 0.3, Unit::Ratio));
                v.push(Param::menu(SOUND, "Sound", sounds(*k).0, 0.0));
                v
            })
            .collect()
    });
    &all[KINDS.iter().position(|x| x.1 == k).unwrap_or(0)]
}

/// The low-pass corner for a Filter Cutoff value: 150 Hz at 0 up to 20 kHz at 1.
pub fn cutoff_hz(v: f32) -> f32 {
    150.0 * (20000.0f32 / 150.0).powf(v.clamp(0.0, 1.0))
}

pub struct LegacyGm {
    pub kind: Kind,
    engine: Engine,
    inner: Box<dyn Instrument>,
    rate: f32,
    vals: [f32; 5],
    lp: [[f32; 2]; 2],
    held: u32,
    fade: f32,
    bl: Vec<f32>,
    br: Vec<f32>,
}

impl LegacyGm {
    pub fn new(kind: Kind, rate: f32) -> LegacyGm {
        let engine = engine_of(kind, 0);
        let inner = make(engine, rate);
        let mut g = LegacyGm { kind, engine, inner, rate, vals: [0.0; 5], lp: [[0.0; 2]; 2], held: 0, fade: 1.0, bl: Vec::new(), br: Vec::new() };
        for p in params_of(kind) {
            g.set(p.id, p.default);
        }
        g
    }

    /// The engine's parameter of that name (id, min, max).
    fn inner_param(&self, names: &[&str]) -> Option<(u32, f32, f32)> {
        self.inner.params().iter().find(|p| names.contains(&p.name)).map(|p| (p.id, p.min, p.max))
    }

    /// A 0–1 slider onto the engine's time parameter (squared: finer at the short end).
    fn set_time(&mut self, names: &[&str], v: f32) {
        if let Some((id, lo, hi)) = self.inner_param(names) {
            self.inner.set(id, lo + (hi - lo) * v * v);
        }
    }

    /// The engine's value for a parameter name (tests).
    pub fn inner_value(&self, name: &str) -> Option<f32> {
        self.inner_param(&[name]).map(|(id, _, _)| self.inner.get(id))
    }
}

impl Plugin for LegacyGm {
    fn params(&self) -> &[Param] {
        params_of(self.kind)
    }
    fn get(&self, id: u32) -> f32 {
        self.vals.get(id as usize).copied().unwrap_or(0.0)
    }
    fn set(&mut self, id: u32, v: f32) {
        let Some(p) = params_of(self.kind).iter().find(|p| p.id == id) else { return };
        let v = v.clamp(p.min, p.max);
        self.vals[id as usize] = v;
        match id {
            ATTACK => self.set_time(&["Attack"], v),
            RELEASE => self.set_time(&["Release", "Damper Release"], v),
            SOUND => {
                let i = v.round() as usize;
                // a sound on another engine: that engine replaces the old one (its sliders
                // carried over)
                let e = engine_of(self.kind, i);
                if e != self.engine {
                    self.inner = make(e, self.rate);
                    self.engine = e;
                    let (a, r) = (self.vals[ATTACK as usize], self.vals[RELEASE as usize]);
                    if has_attack(self.kind) {
                        self.set_time(&["Attack"], a);
                    }
                    self.set_time(&["Release", "Damper Release"], r);
                }
                let model = sounds(self.kind).1.get(i).copied().unwrap_or(0);
                if let Some((mid, _, _)) = self.inner_param(&["Model", "Kit"]) {
                    self.inner.set(mid, model as f32);
                }
            }
            _ => {}
        }
    }
    fn reset(&mut self) {
        self.inner.reset();
        self.lp = [[0.0; 2]; 2];
        self.held = 0;
        self.fade = 1.0;
    }
    fn tail(&self) -> f32 {
        self.inner.tail().max(1.0)
    }
}

impl Instrument for LegacyGm {
    fn note_on(&mut self, pitch: u8, velocity: u8) {
        if velocity == 0 {
            return self.note_off(pitch);
        }
        self.held += 1;
        self.fade = 1.0;
        self.inner.note_on(pitch, velocity);
    }
    fn note_off(&mut self, pitch: u8) {
        self.held = self.held.saturating_sub(1);
        self.inner.note_off(pitch);
    }
    fn controller(&mut self, cc: u8, value: u8) {
        self.inner.controller(cc, value);
    }
    fn pitch_bend(&mut self, value: i16) {
        self.inner.pitch_bend(value);
    }
    fn pressure(&mut self, value: u8) {
        self.inner.pressure(value);
    }
    // (MPE: the channel-aware messages reach the instrument inside)
    fn note_on_ch(&mut self, ch: u8, pitch: u8, velocity: u8) {
        if velocity > 0 {
            self.held += 1;
            self.fade = 1.0;
        }
        self.inner.note_on_ch(ch, pitch, velocity)
    }
    fn note_off_ch(&mut self, ch: u8, pitch: u8) {
        self.held = self.held.saturating_sub(1);
        self.inner.note_off_ch(ch, pitch)
    }
    fn pitch_bend_ch(&mut self, ch: u8, value: i16) {
        self.inner.pitch_bend_ch(ch, value)
    }
    fn pressure_ch(&mut self, ch: u8, value: u8) {
        self.inner.pressure_ch(ch, value)
    }
    fn controller_ch(&mut self, ch: u8, cc: u8, value: u8) {
        self.inner.controller_ch(ch, cc, value)
    }
    fn release_velocity_ch(&mut self, ch: u8, pitch: u8, velocity: u8) {
        self.inner.release_velocity_ch(ch, pitch, velocity)
    }
    fn mpe_zones(&mut self, zones: lg_dsp::mpe::Zones) {
        self.inner.mpe_zones(zones)
    }
    fn takes_mpe(&self) -> bool {
        self.inner.takes_mpe()
    }
    fn set_tempo(&mut self, bpm: f64) {
        self.inner.set_tempo(bpm);
    }
    fn render(&mut self, left: &mut [f32], right: &mut [f32]) {
        let n = left.len();
        self.bl.clear();
        self.bl.resize(n, 0.0);
        self.br.clear();
        self.br.resize(n, 0.0);
        self.inner.render(&mut self.bl, &mut self.br);
        let cut = self.vals[CUTOFF as usize];
        let a = if cut >= 0.995 { 1.0 } else { 1.0 - (-std::f32::consts::TAU * cutoff_hz(cut) / self.rate).exp() };
        let gain = self.vals[VOLUME as usize] * 1.25;
        // Drum Kits: the hits fade once every key is up (Release at the top: they ring out)
        let rel = self.vals[RELEASE as usize];
        let step = if self.kind == Kind::DrumKits && rel < 0.99 { (-1.0 / ((0.03 + rel * rel * 4.0) * self.rate)).exp() } else { 1.0 };
        for i in 0..n {
            if self.held == 0 {
                self.fade *= step;
            }
            for (c, (buf, out)) in [(&self.bl, &mut *left), (&self.br, &mut *right)].into_iter().enumerate() {
                let s = &mut self.lp[c];
                s[0] += a * (buf[i] - s[0]);
                s[1] += a * (s[0] - s[1]);
                out[i] += s[1] * gain * self.fade;
            }
        }
    }
    fn as_any_mut(&mut self) -> Option<&mut dyn std::any::Any> {
        Some(self)
    }
    fn as_any(&self) -> Option<&dyn std::any::Any> {
        Some(self)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn play(g: &mut LegacyGm, pitch: u8, hold: usize, total: usize) -> Vec<f32> {
        let mut out = Vec::new();
        g.note_on(pitch, 100);
        let mut done = 0;
        let mut off = false;
        while done < total {
            if !off && done >= hold {
                g.note_off(pitch);
                off = true;
            }
            let (mut l, mut r) = (vec![0.0; 256], vec![0.0; 256]);
            g.render(&mut l, &mut r);
            out.extend(l);
            done += 256;
        }
        out
    }

    fn rms(x: &[f32]) -> f32 {
        (x.iter().map(|v| v * v).sum::<f32>() / x.len().max(1) as f32).sqrt()
    }

    /// Energy of the sample-to-sample difference: a measure of brightness.
    fn bright(x: &[f32]) -> f32 {
        rms(&x.windows(2).map(|w| w[1] - w[0]).collect::<Vec<_>>()) / rms(x).max(1e-9)
    }

    #[test]
    fn every_kind_sounds_and_has_logics_sliders() {
        for (name, k) in KINDS {
            let mut g = LegacyGm::new(*k, 44100.0);
            let names: Vec<&str> = g.params().iter().map(|p| p.name).collect();
            let want: &[&str] = if has_attack(*k) { &["Volume", "Filter Cutoff", "Attack", "Release", "Sound"] } else { &["Volume", "Filter Cutoff", "Release", "Sound"] };
            assert_eq!(names, want, "{name}");
            let pitch = if *k == Kind::DrumKits { 38 } else { 55 };
            assert!(rms(&play(&mut g, pitch, 8192, 16384)) > 1e-4, "{name} is silent");
            assert_eq!(kind_of(name), Some(*k));
        }
    }

    #[test]
    fn filter_cutoff_darkens_and_volume_scales() {
        let mut g = LegacyGm::new(Kind::Guitar, 44100.0);
        let open = play(&mut g, 52, 8192, 8192);
        let mut d = LegacyGm::new(Kind::Guitar, 44100.0);
        d.set(CUTOFF, 0.1);
        let dark = play(&mut d, 52, 8192, 8192);
        assert!(bright(&dark) < bright(&open) * 0.5, "{} {}", bright(&dark), bright(&open));
        let mut q = LegacyGm::new(Kind::Guitar, 44100.0);
        q.set(VOLUME, 0.2);
        let quiet = play(&mut q, 52, 8192, 8192);
        assert!(rms(&quiet) < rms(&open) * 0.3);
    }

    #[test]
    fn attack_release_and_sound_reach_the_engine() {
        let mut g = LegacyGm::new(Kind::Strings, 44100.0);
        g.set(ATTACK, 1.0);
        g.set(RELEASE, 1.0);
        assert_eq!(g.inner_value("Attack"), Some(5.0));
        assert_eq!(g.inner_value("Release"), Some(8.0));
        g.set(SOUND, 3.0);
        assert_eq!(g.inner_value("Model"), Some(11.0));
        let mut p = LegacyGm::new(Kind::Piano, 44100.0);
        p.set(RELEASE, 1.0);
        assert_eq!(p.inner_value("Damper Release"), Some(2.0));
        let mut v = LegacyGm::new(Kind::Voice, 44100.0);
        assert_eq!(v.inner_value("Model"), Some(7.0));
        v.set(SOUND, 1.0);
        assert_eq!(v.inner_value("Model"), Some(8.0));
    }

    #[test]
    fn every_sound_of_every_kind_plays_on_its_engine() {
        for (name, k) in KINDS {
            let n = sounds(*k).0.len();
            for i in 0..n {
                let mut g = LegacyGm::new(*k, 44100.0);
                g.set(SOUND, i as f32);
                assert_eq!(g.engine, engine_of(*k, i));
                let pitch = match (*k, engine_of(*k, i)) {
                    (Kind::DrumKits, E::Percussion) => 63,
                    (Kind::DrumKits, _) => 38,
                    _ => 55,
                };
                let x = play(&mut g, pitch, 8192, 16384);
                assert!(rms(&x) > 1e-4, "{name} sound {} is silent", sounds(*k).0[i]);
                assert!(x.iter().all(|v| v.is_finite() && v.abs() < 4.0), "{name} {}", sounds(*k).0[i]);
            }
        }
    }

    #[test]
    fn legacy_sound_lists_cover_logics_instruments() {
        let has = |k: Kind, names: &[&str]| names.iter().all(|n| sounds(k).0.contains(n));
        assert!(has(Kind::DrumKits, &["Orchestral Kit", "Latin Kit", "Brush Kit", "Electronic Pop"]));
        assert!(has(Kind::Horns, &["Brass Section", "Trumpet", "Trombone", "French Horn", "Tuba"]));
        assert!(has(Kind::Piano, &["Concert Grand", "Jazz Grand", "Accordion", "Harpsichord", "Warm Pad"]));
        assert!(has(Kind::Strings, &["Strings Section", "Violin", "Viola", "Cello", "Harp", "Sitar", "Koto", "Zither"]));
        assert!(has(Kind::TunedPercussion, &["Vibraphone", "Xylophone", "Timpani", "Steel Drum"]));
        assert!(has(Kind::Woodwind, &["Flute", "Reed (Clarinet/Sax)", "Pan Flute", "Shakuhachi"]));
        assert!(has(Kind::TonewheelOrgan, &["Tonewheel B3", "Transistor Combo Organ", "Electronic Spinet Organ"]));
        // switching engines keeps the sliders: Release reaches the new engine
        let mut g = LegacyGm::new(Kind::Strings, 44100.0);
        g.set(RELEASE, 1.0);
        g.set(SOUND, 7.0);
        assert_eq!(g.engine, E::Plucks);
        assert_eq!(g.inner_value("Model"), Some(4.0));
        assert_eq!(g.inner_value("Release"), Some(3.0));
    }

    #[test]
    fn drum_kits_release_fades_the_hit_after_the_key_is_up() {
        let tail = |rel: f32| {
            let mut g = LegacyGm::new(Kind::DrumKits, 44100.0);
            g.set(RELEASE, rel);
            let x = play(&mut g, 49, 512, 22050);
            rms(&x[11025..])
        };
        assert!(tail(0.0) < tail(1.0) * 0.1, "{} {}", tail(0.0), tail(1.0));
    }
}
