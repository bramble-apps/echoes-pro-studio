//! Meow: a "meowizer" (Studio's own implementation, written from a behavioural description of
//! Meowsynth / nyasynth; no code from either). One band-limited sawtooth per voice plus white
//! noise, through a resonant biquad whose cutoff the Meow envelope sweeps on every note (the
//! meow), shaped by the same envelope; monocat (mono, crossfaded retrigger with legato glide) or
//! polycat (poly); a global tempo-synced vibrato with per-voice fade-in; a one-tap sample-based
//! chorus; and a power-style dB master gain (10^(dB/10)).

use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};

use crate::dsp::Rng;
use crate::poly::Params;
use lg_dsp::{Instrument, Param, Plugin, Unit};

pub mod p {
    pub const ATTACK: u32 = 20;
    pub const DECAY: u32 = 21;
    pub const SUSTAIN: u32 = 22;
    pub const RELEASE: u32 = 23;
    pub const VIB_AMOUNT: u32 = 24;
    pub const VIB_ATTACK: u32 = 25;
    pub const VIB_RATE: u32 = 26;
    pub const PORTAMENTO: u32 = 27;
    pub const NOISE: u32 = 28;
    pub const CHORUS: u32 = 29;
    pub const PITCHBEND: u32 = 30;
    pub const POLYCAT: u32 = 31;
    pub const MASTER: u32 = 32;
    pub const CUTOFF: u32 = 33;
    pub const ENVMOD: u32 = 34;
    pub const Q: u32 = 35;
    pub const FILTER_TYPE: u32 = 36;
    pub const DRY_WET: u32 = 37;
    pub const CH_DEPTH: u32 = 38;
    pub const CH_DISTANCE: u32 = 39;
    pub const CH_RATE: u32 = 40;
    pub const VIB_SHAPE: u32 = 41;
    pub const CH_SHAPE: u32 = 42;
}

/// The vibrato speeds, in cycles per beat.
pub const RATES: &[&str] = &["4 bar", "2 bar", "1 bar", "1/2", "1/4", "1/8", "1/12", "1/16"];
const RATE_CPB: [f32; 8] = [1.0 / 16.0, 1.0 / 8.0, 1.0 / 4.0, 0.5, 1.0, 2.0, 3.0, 4.0];
pub const FILTERS: &[&str] = &["Single-pole Low Pass", "Low Pass", "High Pass", "Band Pass", "Notch"];
pub const SHAPES: &[&str] = &["Sine", "Sawtooth", "Triangle"];

pub static PARAMS: &[Param] = &[
    Param::new(p::ATTACK, "Meow Attack", 0.001, 10.0, 0.03, Unit::Seconds),
    Param::new(p::DECAY, "Meow Decay", 0.001, 5.0, 1.25, Unit::Seconds),
    Param::new(p::SUSTAIN, "Meow Sustain", -24.0, 0.0, -15.0, Unit::Db),
    Param::new(p::RELEASE, "Meow Release", 0.001, 4.0, 0.49, Unit::Seconds),
    Param::new(p::VIB_AMOUNT, "Vibrato Amount", 0.0, 1.0, 0.0, Unit::Ratio),
    Param::new(p::VIB_ATTACK, "Vibrato Attack", 0.0, 5.0, 0.0, Unit::Seconds),
    Param::menu(p::VIB_RATE, "Vibrato Rate", RATES, 5.0),
    Param::new(p::PORTAMENTO, "Portamento", 0.0001, 5.0, 0.12, Unit::Seconds),
    Param::new(p::NOISE, "Noise", 0.0, 1.0, 0.0, Unit::Ratio),
    Param::new(p::CHORUS, "Chorus", 0.0, 1.0, 0.0, Unit::Ratio),
    Param::new(p::PITCHBEND, "Pitchbend", 1.0, 12.0, 12.0, Unit::Semitones),
    Param::new(p::POLYCAT, "Polycat", 0.0, 1.0, 0.0, Unit::OnOff),
    Param::new(p::MASTER, "Master Volume", -36.0, 12.0, -6.0, Unit::Db),
    Param::new(p::CUTOFF, "Filter Cutoff", 20.0, 22100.0, 350.0, Unit::Hz),
    Param::new(p::ENVMOD, "Filter EnvMod", 0.0, 22100.0, 7000.0, Unit::Hz),
    Param::new(p::Q, "Filter Q", 0.01, 10.0, 2.5, Unit::None),
    Param::menu(p::FILTER_TYPE, "Filter Type", FILTERS, 1.0),
    Param::new(p::DRY_WET, "Filter Dry/Wet", 0.0, 1.0, 1.0, Unit::Ratio),
    Param::new(p::CH_DEPTH, "Chorus Depth", 0.0, 100.0, 44.0, Unit::None),
    Param::new(p::CH_DISTANCE, "Chorus Distance", 0.0, 1000.0, 450.0, Unit::None),
    Param::new(p::CH_RATE, "Chorus Rate", 0.1, 10.0, 0.33, Unit::Hz),
    Param::menu(p::VIB_SHAPE, "Vibrato Note Shape", SHAPES, 2.0),
    Param::menu(p::CH_SHAPE, "Chorus Note Shape", SHAPES, 0.0),
];

/// The presets the Library lists (name, settings): the default plus Studio's own.
pub static PRESETS: &[(&str, &[(u32, f32)])] = &[
    ("Meow", &[]),
    ("Meow Kitten", &[(p::ATTACK, 0.012), (p::DECAY, 0.6), (p::CUTOFF, 500.0), (p::ENVMOD, 9000.0), (p::PORTAMENTO, 0.06), (p::MASTER, -8.0)]),
    ("Meow Alley Cat", &[(p::ATTACK, 0.08), (p::DECAY, 2.0), (p::Q, 4.5), (p::NOISE, 0.2), (p::VIB_AMOUNT, 0.3), (p::VIB_ATTACK, 0.4), (p::VIB_RATE, 6.0)]),
    ("Meow Purring Cat", &[(p::NOISE, 0.6), (p::CUTOFF, 200.0), (p::ENVMOD, 2500.0), (p::SUSTAIN, -6.0), (p::RELEASE, 1.2), (p::Q, 1.2)]),
    ("Meow Cat Choir", &[(p::POLYCAT, 1.0), (p::CHORUS, 0.6), (p::VIB_AMOUNT, 0.15), (p::VIB_ATTACK, 0.8), (p::RELEASE, 1.5), (p::MASTER, -10.0)]),
];

/// Knob travel (0..1) for a value, with the knob's taper; and back.
pub fn to_norm(id: u32, v: f32) -> f32 {
    let Some(d) = PARAMS.iter().find(|x| x.id == id) else { return 0.0 };
    let lin = ((v - d.min) / (d.max - d.min)).clamp(0.0, 1.0);
    match d.unit {
        Unit::Seconds => lin.powf(0.25),
        Unit::Db if id == p::SUSTAIN => lin.powf(1.3),
        Unit::Hz => ((v.max(d.min.max(1.0)) / d.min.max(1.0)).ln() / (d.max / d.min.max(1.0)).ln()).clamp(0.0, 1.0),
        _ => lin,
    }
}

pub fn from_norm(id: u32, n: f32) -> f32 {
    let Some(d) = PARAMS.iter().find(|x| x.id == id) else { return 0.0 };
    let n = n.clamp(0.0, 1.0);
    let lin = match d.unit {
        Unit::Seconds => n.powi(4),
        Unit::Db if id == p::SUSTAIN => n.powf(1.0 / 1.3),
        Unit::Hz => return d.min.max(1.0) * (d.max / d.min.max(1.0)).powf(n),
        _ => n,
    };
    let v = d.min + lin * (d.max - d.min);
    if matches!(d.unit, Unit::Menu | Unit::OnOff) || id == p::PITCHBEND { v.round() } else { v }
}

/// The envelope's sustain level: the Sustain knob's normalised position (not its dB gain).
pub fn sustain_level(db: f32) -> f32 {
    to_norm(p::SUSTAIN, db)
}

/// Raw envelope level 0..1 to gain: (x³ + x) / 2.
pub fn shape(x: f32) -> f32 {
    (x * x * x + x) * 0.5
}

/// Velocity (0..1) eased for the filter sweep.
pub fn eased(v: f32) -> f32 {
    (2f32.powf(10.0 * v) - 1.0) / 1023.0
}

/// The master gain: a power-style dB, silence at -70 dB or below.
pub fn master_gain(db: f32) -> f32 {
    if db <= -70.0 { 0.0 } else { 10f32.powf(db / 10.0) }
}

fn lfo(shape: usize, phase: f32) -> f32 {
    match shape {
        0 => (phase * std::f32::consts::TAU).sin(),
        1 => 2.0 * phase - 1.0,
        _ => 1.0 - 4.0 * (phase - 0.5).abs(),
    }
}

fn note_oct(n: u8) -> f32 {
    440f32.log2() + (n as f32 - 69.0) / 12.0
}

/// A cookbook biquad (direct form I).
#[derive(Clone, Copy, Default)]
struct Bq {
    b: [f32; 3],
    a: [f32; 2],
    x: [f32; 2],
    y: [f32; 2],
}

impl Bq {
    fn set(&mut self, kind: usize, hz: f32, q: f32, rate: f32) {
        let w = std::f32::consts::TAU * hz / rate;
        if kind == 0 {
            let k = (-w).exp();
            self.b = [1.0 - k, 0.0, 0.0];
            self.a = [-k, 0.0];
            return;
        }
        let (s, c) = w.sin_cos();
        let al = s / (2.0 * q.max(0.01));
        let (b, a0) = match kind {
            1 => ([(1.0 - c) / 2.0, 1.0 - c, (1.0 - c) / 2.0], 1.0 + al),
            2 => ([(1.0 + c) / 2.0, -(1.0 + c), (1.0 + c) / 2.0], 1.0 + al),
            3 => ([al, 0.0, -al], 1.0 + al),
            _ => ([1.0, -2.0 * c, 1.0], 1.0 + al),
        };
        self.b = [b[0] / a0, b[1] / a0, b[2] / a0];
        self.a = [-2.0 * c / a0, (1.0 - al) / a0];
    }
    fn run(&mut self, x: f32) -> f32 {
        let y = self.b[0] * x + self.b[1] * self.x[0] + self.b[2] * self.x[1] - self.a[0] * self.y[0] - self.a[1] * self.y[1];
        self.x = [x, self.x[0]];
        self.y = [y, self.y[0]];
        y
    }
}

#[derive(Clone, Copy)]
struct S {
    attack: f32,
    decay: f32,
    sustain: f32,
    release: f32,
    vib_amount: f32,
    vib_attack: f32,
    porta: f32,
    noise: f32,
    cutoff: f32,
    q: f32,
    kind: usize,
    mix: f32,
}

const XFADE: u32 = 44;

pub(crate) struct Voice {
    pub(crate) note: u8,
    vel: f32,
    /// Where the sweep ends (Hz), fixed at the note start.
    top: f32,
    phase: f32,
    start: Option<f32>,
    age: f32,
    /// Seconds since release and the raw level then.
    rel: Option<(f32, f32)>,
    vib_rel: f32,
    pub(crate) raw: f32,
    pub(crate) cutoff: f32,
    pub(crate) oct: f32,
    filt: Bq,
    count: u32,
    /// Crossfade: +1 in, -1 out, with samples done.
    fade: (i8, u32),
}

impl Voice {
    fn env(&self, s: &S) -> f32 {
        let t = self.age;
        let held = if s.attack > 0.0 && t < s.attack {
            t / s.attack
        } else if s.decay > 0.0 && t < s.attack + s.decay {
            1.0 - (1.0 - s.sustain) * (t - s.attack) / s.decay
        } else {
            s.sustain
        };
        match self.rel {
            None => held,
            Some((tr, from)) => {
                if s.release <= 0.0 { 0.0 } else { (from * (1.0 - tr / s.release)).max(0.0) }
            }
        }
    }
    fn dead(&self, s: &S) -> bool {
        self.fade.0 < 0 && self.fade.1 >= XFADE || self.rel.is_some_and(|(tr, _)| tr > s.release)
    }
    fn release(&mut self, s: &S) {
        if self.rel.is_none() {
            self.rel = Some((0.0, self.env(s)));
            self.vib_rel = self.vib_mult(s);
        }
    }
    fn vib_mult(&self, s: &S) -> f32 {
        let held = if s.vib_attack <= 0.0 { 1.0 } else { (self.age / s.vib_attack).min(1.0) };
        match self.rel {
            None => held,
            Some((tr, _)) => self.vib_rel * (1.0 - tr / 5.0).max(0.0),
        }
    }
    fn pitch(&self, s: &S) -> f32 {
        let x = note_oct(self.note);
        match self.start {
            Some(a) if s.porta > 0.0 => a + (x - a) * (self.age / s.porta).min(1.0),
            _ => x,
        }
    }
}

pub struct Meow {
    params: Params,
    rate: f32,
    s: S,
    voices: Vec<Voice>,
    keys: Vec<(u8, f32)>,
    rng: Rng,
    bpm: f32,
    vib_phase: f32,
    bend: f32,
    bend_inc: f32,
    bend_left: u32,
    ch_buf: Vec<f32>,
    ch_pos: usize,
    ch_phase: f32,
    ch_lp: Bq,
    level: Arc<AtomicU32>,
}

const CH_LEN: usize = 1300;

impl Meow {
    pub fn new(rate: f32) -> Meow {
        let mut m = Meow {
            params: Params::new(PARAMS),
            rate,
            s: S { attack: 0.0, decay: 0.0, sustain: 0.0, release: 0.0, vib_amount: 0.0, vib_attack: 0.0, porta: 0.0, noise: 0.0, cutoff: 0.0, q: 1.0, kind: 1, mix: 1.0 },
            voices: Vec::with_capacity(32),
            keys: Vec::with_capacity(16),
            rng: Rng::new(4242),
            bpm: 120.0,
            vib_phase: 0.0,
            bend: 0.0,
            bend_inc: 0.0,
            bend_left: 0,
            ch_buf: vec![0.0; CH_LEN],
            ch_pos: 0,
            ch_phase: 0.0,
            ch_lp: Bq::default(),
            level: Arc::new(AtomicU32::new(0)),
        };
        m.ch_lp.set(1, rate * 0.25, 0.1, rate);
        m.update();
        m
    }
    /// A preset by name, its settings applied.
    pub fn preset(name: &str, rate: f32) -> Option<Meow> {
        let (_, set) = PRESETS.iter().find(|x| x.0 == name)?;
        let mut m = Meow::new(rate);
        for &(id, v) in set.iter() {
            m.set(id, v);
        }
        Some(m)
    }
    /// The loudest voice's level now (velocity × shaped envelope, 0..1): the cat's mouth.
    pub fn level(&self) -> f32 {
        f32::from_bits(self.level.load(Ordering::Relaxed))
    }
    /// Any key held now (a voice not yet released): the cat's mouth stays open.
    pub fn gated(&self) -> bool {
        self.voices.iter().any(|v| v.rel.is_none() && v.fade.0 >= 0)
    }
    fn p(&self, id: u32) -> f32 {
        self.params.get(id)
    }
    fn update(&mut self) {
        self.s = S {
            attack: self.p(p::ATTACK),
            decay: self.p(p::DECAY),
            sustain: sustain_level(self.p(p::SUSTAIN)),
            release: self.p(p::RELEASE),
            vib_amount: self.p(p::VIB_AMOUNT),
            vib_attack: self.p(p::VIB_ATTACK),
            porta: self.p(p::PORTAMENTO),
            noise: self.p(p::NOISE),
            cutoff: self.p(p::CUTOFF),
            q: self.p(p::Q),
            kind: self.p(p::FILTER_TYPE).round() as usize,
            mix: self.p(p::DRY_WET),
        };
    }
    fn start_voice(&mut self, note: u8, vel: f32, start: Option<f32>, fade_in: bool) {
        let mut filt = Bq::default();
        filt.set(1, 10000f32.min(self.rate * 0.45), 0.707, self.rate);
        let top = self.s.cutoff + self.p(p::ENVMOD) * eased(vel);
        self.voices.push(Voice {
            note,
            vel,
            top,
            phase: 0.0,
            start,
            age: 0.0,
            rel: None,
            vib_rel: 0.0,
            raw: 0.0,
            cutoff: self.s.cutoff,
            oct: start.unwrap_or(note_oct(note)),
            filt,
            count: 0,
            fade: (if fade_in { 1 } else { 0 }, 0),
        });
    }
    /// Monocat: the newest voice fades out and a fresh one for `note` fades in.
    fn mono_switch(&mut self, note: u8, vel: f32) {
        let s = self.s;
        let mut start = None;
        let mut any = false;
        if let Some(old) = self.voices.iter_mut().rev().find(|v| v.fade.0 >= 0) {
            any = true;
            if old.rel.is_none() {
                start = Some(old.oct);
            }
            old.release(&s);
            old.fade = (-1, 0);
        }
        for v in self.voices.iter_mut() {
            if v.fade.0 >= 0 {
                v.fade = (-1, 0);
            }
        }
        self.start_voice(note, vel, start, any);
    }
    fn release_all(&mut self) {
        let s = self.s;
        for v in &mut self.voices {
            v.release(&s);
        }
    }
    #[cfg(test)]
    pub(crate) fn voices(&self) -> &[Voice] {
        &self.voices
    }
    /// Old (pre-rework) parameter ids, kept loading: Attack, Release, Vibrato, Polyphony
    /// (more than one voice = Polycat), Chorus and Volume carry over; the rest are dropped.
    fn migrate(&mut self, id: u32, v: f32) {
        match id {
            4 => self.set(p::VIB_AMOUNT, v),
            9 => self.set(p::ATTACK, v),
            10 => self.set(p::RELEASE, v),
            11 => self.set(p::POLYCAT, if v > 1.5 { 1.0 } else { 0.0 }),
            12 => self.set(p::CHORUS, v),
            13 => self.set(p::MASTER, v - 6.0),
            _ => {}
        }
    }
}

impl Plugin for Meow {
    fn params(&self) -> &[Param] {
        PARAMS
    }
    fn get(&self, id: u32) -> f32 {
        self.params.get(id)
    }
    fn set(&mut self, id: u32, v: f32) {
        if id < p::ATTACK {
            return self.migrate(id, v);
        }
        if self.params.set(id, v) {
            self.update();
        }
    }
    fn reset(&mut self) {
        self.voices.clear();
        self.keys.clear();
        self.ch_buf.fill(0.0);
        self.level.store(0, Ordering::Relaxed);
    }
    fn tail(&self) -> f32 {
        self.p(p::RELEASE) + 0.1
    }
    fn value_text(&self, id: u32, v: f32) -> Option<String> {
        let d = PARAMS.iter().find(|x| x.id == id)?;
        Some(match d.unit {
            Unit::Seconds if v < 1.0 => format!("{:.1} ms", v * 1000.0),
            Unit::Seconds => format!("{v:.2} sec"),
            Unit::Ratio => format!("{:.0} %", v * 100.0),
            Unit::Db => format!("{v:.1} dB"),
            Unit::Hz if v >= 1000.0 => format!("{:.2} kHz", v / 1000.0),
            Unit::Hz => format!("{v:.1} Hz"),
            Unit::Menu => d.choices.get(v.round() as usize)?.to_string(),
            Unit::OnOff => (if v >= 0.5 { "On" } else { "Off" }).to_string(),
            Unit::Semitones => format!("{:.0}", v.round()),
            _ if id == p::Q => format!("{v:.2}"),
            _ => format!("{v:.0} samples"),
        })
    }
}

impl Instrument for Meow {
    fn note_on(&mut self, pitch: u8, velocity: u8) {
        if velocity == 0 {
            return self.note_off(pitch);
        }
        let vel = velocity as f32 / 127.0;
        let prev = self.keys.last().map(|k| k.0);
        self.keys.retain(|k| k.0 != pitch);
        self.keys.push((pitch, vel));
        if self.p(p::POLYCAT) >= 0.5 {
            let start = prev.filter(|&n| n != pitch).map(note_oct);
            self.start_voice(pitch, vel, start, false);
        } else {
            self.mono_switch(pitch, vel);
        }
    }
    fn note_off(&mut self, pitch: u8) {
        let newest = self.keys.last().is_some_and(|k| k.0 == pitch);
        self.keys.retain(|k| k.0 != pitch);
        if self.p(p::POLYCAT) >= 0.5 {
            let s = self.s;
            for v in self.voices.iter_mut().filter(|v| v.note == pitch) {
                v.release(&s);
            }
        } else if let Some(&(n, vel)) = self.keys.last() {
            if newest {
                self.mono_switch(n, vel);
            }
        } else {
            self.release_all();
        }
    }
    fn controller(&mut self, cc: u8, _value: u8) {
        // other controllers (sustain pedal too) are ignored; all-notes-off releases
        if cc == 120 || cc == 123 {
            self.keys.clear();
            self.release_all();
        }
    }
    fn pitch_bend(&mut self, value: i16) {
        let target = value as f32 / 8192.0;
        let n = (0.1 * self.rate).max(1.0) as u32;
        self.bend_inc = (target - self.bend) / n as f32;
        self.bend_left = n;
    }
    fn set_tempo(&mut self, bpm: f64) {
        self.bpm = if bpm > 0.0 { bpm as f32 } else { 120.0 };
    }
    fn as_any_mut(&mut self) -> Option<&mut dyn std::any::Any> {
        Some(self)
    }
    fn as_any(&self) -> Option<&dyn std::any::Any> {
        Some(self)
    }
    fn render(&mut self, left: &mut [f32], right: &mut [f32]) {
        let n = left.len().min(right.len());
        let rate = self.rate;
        let dt = 1.0 / rate;
        let mut pos = 0;
        while pos < n {
            let m = (n - pos).min(64);
            // parameters are read once per block
            let s = self.s;
            let gain = master_gain(self.p(p::MASTER));
            let bend_range = self.p(p::PITCHBEND).round();
            let vib_cpb = RATE_CPB[(self.p(p::VIB_RATE).round() as usize).min(7)];
            let vib_shape = self.p(p::VIB_SHAPE).round() as usize;
            let mix = self.p(p::CHORUS);
            let (depth, dist) = (self.p(p::CH_DEPTH), self.p(p::CH_DISTANCE));
            let ch_inc = self.p(p::CH_RATE) * dt;
            let ch_shape = self.p(p::CH_SHAPE).round() as usize;
            let vib_inc = vib_cpb * self.bpm / 60.0 * dt;
            let lo = s.cutoff;
            let max_hz = 0.495 * rate;
            for k in 0..m {
                self.vib_phase = (self.vib_phase + vib_inc).fract();
                let vib = lfo(vib_shape, self.vib_phase) * s.vib_amount * 2.0;
                if self.bend_left > 0 {
                    self.bend += self.bend_inc;
                    self.bend_left -= 1;
                }
                let bend = self.bend * bend_range;
                let noise = if s.noise > 0.01 { self.rng.bipolar() * s.noise } else { 0.0 };
                let mut sum = 0.0;
                for v in self.voices.iter_mut() {
                    let raw = v.env(&s);
                    v.raw = raw;
                    let oct = v.pitch(&s) + (vib * v.vib_mult(&s) + bend) / 12.0;
                    v.oct = oct;
                    let inc = (2f32.powf(oct) * dt).min(0.5);
                    let mut saw = 2.0 * v.phase - 1.0;
                    // polynomial band-limited step at the wrap
                    let t = v.phase;
                    if t < inc {
                        let x = t / inc;
                        saw -= x + x - x * x - 1.0;
                    } else if t > 1.0 - inc {
                        let x = (t - 1.0) / inc;
                        saw -= x * x + x + x + 1.0;
                    }
                    v.phase += inc;
                    if v.phase >= 1.0 {
                        v.phase -= 1.0;
                    }
                    let dry = saw + noise;
                    if v.count >= 16 && v.count % 16 == 0 {
                        let hi = v.top.max(1.0);
                        let hz = (lo.max(1.0) * (hi / lo.max(1.0)).powf(raw)).clamp(20.0, max_hz);
                        v.cutoff = hz;
                        v.filt.set(s.kind, hz, s.q, rate);
                    }
                    v.count = v.count.wrapping_add(1);
                    let mut f = v.filt.run(dry);
                    if !f.is_finite() {
                        v.filt.x = [0.0; 2];
                        v.filt.y = [0.0; 2];
                        f = dry;
                    }
                    let y = dry + (f - dry) * s.mix;
                    let mut amp = v.vel * shape(raw);
                    match v.fade {
                        (1, c) if c < XFADE => {
                            amp *= c as f32 / XFADE as f32;
                            v.fade.1 += 1;
                        }
                        (-1, c) => {
                            amp *= 1.0 - (c as f32 / XFADE as f32).min(1.0);
                            v.fade.1 += 1;
                        }
                        _ => {}
                    }
                    sum += y * amp;
                    v.age += dt;
                    if let Some((tr, _)) = v.rel.as_mut() {
                        *tr += dt;
                    }
                }
                // chorus (mono in, sample-based delay)
                self.ch_buf[self.ch_pos] = sum;
                self.ch_phase = (self.ch_phase + ch_inc).fract();
                let d = (dist + (lfo(ch_shape, self.ch_phase) + 1.0) * depth).clamp(1.0, (CH_LEN - 3) as f32);
                let rp = self.ch_pos as f32 + CH_LEN as f32 - d;
                let i = rp.floor() as usize;
                let fr = rp - rp.floor();
                let at = |j: usize| self.ch_buf[(i + CH_LEN + j - 1) % CH_LEN];
                let (y0, y1, y2, y3) = (at(0), at(1), at(2), at(3));
                let c1 = 0.5 * (y2 - y0);
                let c2 = y0 - 2.5 * y1 + 2.0 * y2 - 0.5 * y3;
                let c3 = 0.5 * (y3 - y0) + 1.5 * (y1 - y2);
                let wet = self.ch_lp.run(((c3 * fr + c2) * fr + c1) * fr + y1);
                self.ch_pos = (self.ch_pos + 1) % CH_LEN;
                let out = (sum + (wet - sum) * mix) * gain;
                left[pos + k] += out;
                right[pos + k] += out;
            }
            self.voices.retain(|v| !v.dead(&s));
            pos += m;
        }
        let shown = self.voices.iter().map(|v| v.vel * shape(v.raw)).fold(0.0, f32::max);
        self.level.store(shown.clamp(0.0, 1.0).to_bits(), Ordering::Relaxed);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SR: f32 = 44100.0;

    fn run(m: &mut Meow, n: usize) -> Vec<f32> {
        let mut l = vec![0.0; n];
        let mut r = vec![0.0; n];
        m.render(&mut l, &mut r);
        l
    }

    #[test]
    fn a_note_meows() {
        let mut m = Meow::new(SR);
        m.note_on(60, 100);
        let l = run(&mut m, 22050);
        let e: f32 = l.iter().map(|x| x * x).sum();
        assert!(e > 1.0, "silent: {e}");
        assert!(l.iter().all(|x| x.is_finite()));
        assert!(m.level() > 0.0);
        m.note_off(60);
        run(&mut m, 30000);
        assert!(m.voices().is_empty(), "voice deleted after the release");
        assert!(PRESETS.iter().all(|x| Meow::preset(x.0, SR).is_some()));
    }

    #[test]
    fn cutoff_follows_the_envelope() {
        let mut m = Meow::new(SR);
        m.note_on(60, 127);
        let want = |raw: f32| (350f32 * ((350.0 + 7000.0) / 350f32).powf(raw)).clamp(20.0, 0.495 * SR);
        let mut seen = Vec::new();
        for _ in 0..200 {
            run(&mut m, 64);
            let v = &m.voices()[0];
            seen.push(v.cutoff);
            // the cutoff is recalculated every 16 samples: within one step of the envelope now
            assert!((v.cutoff.ln() - want(v.raw).ln()).abs() < 0.08, "{} vs {}", v.cutoff, want(v.raw));
        }
        let peak = seen.iter().cloned().fold(0.0, f32::max);
        assert!(peak > 6000.0, "opens near 7350 Hz: {peak}");
        assert!(seen[2] < peak && *seen.last().unwrap() < peak, "rises then decays");
    }

    #[test]
    fn velocity_scales_the_sweep_and_volume() {
        let top = |vel: u8| {
            let mut m = Meow::new(SR);
            m.note_on(60, vel);
            run(&mut m, 1400); // the attack peak (30 ms)
            (m.voices()[0].cutoff, m.level())
        };
        let (hi, lh) = top(127);
        let (mid, lm) = top(64);
        assert!(hi > mid * 3.0, "{hi} {mid}");
        assert!((lm / lh - 64.0 / 127.0).abs() < 0.05, "linear volume: {lm} {lh}");
        assert!(eased(0.0) == 0.0 && (eased(1.0) - 1.0).abs() < 1e-6);
    }

    #[test]
    fn monocat_crossfades_and_glides_only_legato() {
        let mut m = Meow::new(SR);
        m.note_on(60, 100);
        run(&mut m, 1000);
        m.note_on(67, 100);
        assert_eq!(m.voices().len(), 2);
        let v = &m.voices()[1];
        assert!((v.oct - note_oct(60)).abs() < 1e-3, "legato glides from the held note");
        run(&mut m, 64);
        assert_eq!(m.voices().len(), 1, "old voice gone after the 44-sample crossfade");
        run(&mut m, (0.13 * SR) as usize);
        assert!((m.voices()[0].oct - note_oct(67)).abs() < 0.02, "glide done after Portamento");
        // releasing the newest key returns to the held one
        m.note_off(67);
        assert_eq!(m.voices().last().unwrap().note, 60);
        // a note after release: no glide
        m.note_off(60);
        run(&mut m, 100);
        m.note_on(72, 100);
        assert!((m.voices().last().unwrap().oct - note_oct(72)).abs() < 1e-3);
    }

    #[test]
    fn polycat_plays_chords() {
        let mut m = Meow::new(SR);
        m.set(p::POLYCAT, 1.0);
        m.note_on(60, 100);
        m.note_on(64, 100);
        m.note_on(67, 100);
        run(&mut m, 256);
        assert_eq!(m.voices().len(), 3);
        m.note_off(64);
        assert!(m.voices().iter().filter(|v| v.rel.is_some()).all(|v| v.note == 64));
    }

    #[test]
    fn defaults_match_the_spec() {
        let m = Meow::new(SR);
        let want = [
            (p::ATTACK, 0.03), (p::DECAY, 1.25), (p::SUSTAIN, -15.0), (p::RELEASE, 0.49), (p::VIB_AMOUNT, 0.0),
            (p::VIB_ATTACK, 0.0), (p::VIB_RATE, 5.0), (p::PORTAMENTO, 0.12), (p::NOISE, 0.0), (p::CHORUS, 0.0),
            (p::PITCHBEND, 12.0), (p::POLYCAT, 0.0), (p::MASTER, -6.0), (p::CUTOFF, 350.0), (p::ENVMOD, 7000.0),
            (p::Q, 2.5), (p::FILTER_TYPE, 1.0), (p::DRY_WET, 1.0), (p::CH_DEPTH, 44.0), (p::CH_DISTANCE, 450.0),
            (p::CH_RATE, 0.33), (p::VIB_SHAPE, 2.0), (p::CH_SHAPE, 0.0),
        ];
        for (id, v) in want {
            assert!((m.get(id) - v).abs() < 1e-6, "param {id}");
        }
        assert_eq!(RATES[5], "1/8");
        assert!((master_gain(-6.0) - 0.251).abs() < 0.01 && master_gain(-70.0) == 0.0);
        assert!((shape(0.5) - 0.3125).abs() < 1e-6);
        assert!((sustain_level(-15.0) - 0.3).abs() < 0.05);
        assert_eq!(m.value_text(p::DECAY, 1.25).unwrap(), "1.25 sec");
        assert_eq!(m.value_text(p::ATTACK, 0.03).unwrap(), "30.0 ms");
    }

    #[test]
    fn old_projects_migrate() {
        let mut m = Meow::new(SR);
        m.set(9, 0.2);
        m.set(11, 8.0);
        m.set(0, 1.5);
        assert!((m.get(p::ATTACK) - 0.2).abs() < 1e-6);
        assert_eq!(m.get(p::POLYCAT), 1.0);
    }
}
