//! Monk: a chanting-monk voice (a Delay Lama remake). A Rust port of the DSP of MonkSynth
//! (MIT licence, (c) 2026 Jonathan Taylor; see THIRD-PARTY.md): FOF formant-wave-function
//! synthesis — every pitch period a 20 ms grain of three decaying formant sines plus a breath
//! component is overlap-added —, the vowel moved along a spline through five vowels (X of the
//! pad) and the voice character scaling the formants (Y of the pad), glide on pitch and vowel,
//! jittered vibrato, an ADSR, unison voices with detune and character spread, and MonkSynth's
//! stereo echo. Studio adds a room reverb. Monophonic, like the original (a note stack).

use crate::dsp::{Room, CHUNK};
use crate::poly::Params;
use lg_dsp::{Instrument, Param, Plugin, Unit};
use std::f32::consts::{PI, TAU};

pub mod p {
    pub const VOWEL: u32 = 0;
    pub const VOICE: u32 = 1;
    pub const GLIDE: u32 = 2;
    pub const VIBRATO: u32 = 3;
    pub const VIB_RATE: u32 = 4;
    pub const BREATH: u32 = 5;
    pub const ATTACK: u32 = 6;
    pub const DECAY: u32 = 7;
    pub const SUSTAIN: u32 = 8;
    pub const RELEASE: u32 = 9;
    pub const VOICES: u32 = 10;
    pub const DETUNE: u32 = 11;
    pub const SPREAD: u32 = 12;
    pub const ECHO_MIX: u32 = 13;
    pub const ECHO_RATE: u32 = 14;
    pub const REVERB: u32 = 15;
    pub const VOLUME: u32 = 16;
}

pub static PARAMS: &[Param] = &[
    Param::new(p::VOWEL, "Vowel", 0.0, 1.0, 0.5, Unit::Ratio),
    Param::new(p::VOICE, "Voice", 0.0, 1.0, 0.5, Unit::Ratio),
    Param::new(p::GLIDE, "Glide", 0.0, 1.0, 0.5, Unit::Ratio),
    Param::new(p::VIBRATO, "Vibrato", 0.0, 1.0, 0.0, Unit::Ratio),
    Param::new(p::VIB_RATE, "Vibrato Rate", 0.0, 1.0, 0.5, Unit::Ratio),
    Param::new(p::BREATH, "Breath", 0.0, 1.0, 0.5, Unit::Ratio),
    Param::new(p::ATTACK, "Attack", 0.0, 2.0, 0.0, Unit::Seconds),
    Param::new(p::DECAY, "Decay", 0.0, 2.0, 0.0, Unit::Seconds),
    Param::new(p::SUSTAIN, "Sustain", 0.0, 1.0, 1.0, Unit::Ratio),
    Param::new(p::RELEASE, "Release", 0.0, 3.0, 0.05, Unit::Seconds),
    Param::new(p::VOICES, "Voices", 1.0, 8.0, 1.0, Unit::None),
    Param::new(p::DETUNE, "Detune", 0.0, 50.0, 10.0, Unit::Cents),
    Param::new(p::SPREAD, "Voice Spread", 0.0, 1.0, 0.2, Unit::Ratio),
    Param::new(p::ECHO_MIX, "Echo", 0.0, 1.0, 0.5, Unit::Ratio),
    Param::new(p::ECHO_RATE, "Echo Time", 0.0, 1.0, 0.5, Unit::Ratio),
    Param::new(p::REVERB, "Reverb", 0.0, 1.0, 0.25, Unit::Ratio),
    Param::new(p::VOLUME, "Volume", -40.0, 6.0, 0.0, Unit::Db),
];

/// The presets the Library lists (name, settings).
pub static PRESETS: &[(&str, &[(u32, f32)])] = &[
    ("Monk", &[]),
    ("Monk Choir", &[(p::VOICES, 5.0), (p::DETUNE, 14.0), (p::SPREAD, 0.4), (p::REVERB, 0.55), (p::ATTACK, 0.25), (p::RELEASE, 0.8)]),
    ("Monk Lama Solo", &[(p::VIBRATO, 0.5), (p::GLIDE, 0.7), (p::ECHO_MIX, 0.8)]),
    ("Monk Deep Drone", &[(p::VOICE, 0.1), (p::VOWEL, 0.2), (p::VOICES, 3.0), (p::ATTACK, 0.6), (p::RELEASE, 1.5), (p::REVERB, 0.6)]),
];

const NF: usize = 3;
const FREQS: [[f32; 5]; NF] = [
    [280.0, 450.0, 800.0, 350.0, 270.0],
    [600.0, 800.0, 1150.0, 2000.0, 2140.0],
    [2240.0, 2830.0, 2900.0, 2800.0, 2950.0],
];
const BW: [f32; NF] = [32.5, 47.5, 62.5];
const SEG: usize = 320;
const SPLINE: usize = SEG * 4;
const SINE: usize = 1024;
const OVERLAP: usize = 10240;
const RAMP_TICKS: i32 = 10;
const ANTICLICK: f32 = 0.003;
const MAX_UNISON: usize = 8;

/// The rate-dependent tables every voice reads.
struct Tables {
    sine: Vec<f32>,
    formant: [Vec<f32>; NF],
    window: Vec<f32>,
    decay: Vec<f32>,
    breath: Vec<f32>,
    grain_len: usize,
}

impl Tables {
    fn new(sr: f32) -> Tables {
        let sine = (0..SINE).map(|i| (TAU * i as f32 / SINE as f32).sin()).collect();
        let formant = std::array::from_fn(|f| {
            let q = FREQS[f];
            let pad = [q[0], q[0], q[1], q[2], q[3], q[4], q[4]];
            let mut t = vec![0.0; SPLINE];
            for s in 0..4 {
                let (p0, p1, p2, p3) = (pad[s], pad[s + 1], pad[s + 2], pad[s + 3]);
                for i in 0..SEG {
                    let x = i as f32 / SEG as f32;
                    let (x2, x3) = (x * x, x * x * x);
                    t[s * SEG + i] = 0.5 * (2.0 * p1 + (-p0 + p2) * x + (2.0 * p0 - 5.0 * p1 + 4.0 * p2 - p3) * x2 + (-p0 + 3.0 * p1 - 3.0 * p2 + p3) * x3);
                }
            }
            t
        });
        let n = ((sr * 0.02) as usize).min(3840);
        let mut window = vec![1.0; n];
        let al = (sr * 0.0018) as usize;
        let rs = (sr * 0.013) as usize;
        let rl = (sr * 0.007) as usize;
        for i in 0..al.min(n) {
            window[i] = 0.5 * (1.0 - (PI * i as f32 / al as f32).cos());
        }
        for i in rs..n {
            window[i] = 0.5 * (1.0 - (PI * (rl + i) as f32 / rl as f32).cos());
        }
        let decay: Vec<f32> = (0..n * 4).map(|i| (-50.0 * PI * i as f32 / sr).exp()).collect();
        let (p1, p2) = (sr * 0.000202, sr * 0.000263);
        let breath = (0..n)
            .map(|i| {
                let d1 = decay.get(i * 3).copied().unwrap_or(0.0);
                let d2 = decay.get((i as f32 * 3.5) as usize).copied().unwrap_or(0.0);
                (TAU * i as f32 / p1).sin() * d1 + (TAU * i as f32 / p2).sin() * d2
            })
            .collect();
        Tables { sine, formant, window, decay, breath, grain_len: n }
    }
    fn formant(&self, f: usize, vowel: f32) -> f32 {
        let pos = vowel.clamp(0.0, 1.0) * (SPLINE - 1) as f32;
        let i = (pos as usize).min(SPLINE - 2);
        let fr = pos - i as f32;
        self.formant[f][i] * (1.0 - fr) + self.formant[f][i + 1] * fr
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Stage {
    Idle,
    Attack,
    Decay,
    Sustain,
    Release,
}

struct Voice {
    active: bool,
    cur_pitch: f32,
    target_pitch: f32,
    pitch_step: f32,
    pitch_ticks: i32,
    cur_vowel: f32,
    target_vowel: f32,
    vowel_step: f32,
    vowel_ticks: i32,
    ramp_counter: i32,
    voice: f32,
    vib_phase: f32,
    jitter: f32,
    jitter_count: u32,
    rng: u32,
    grain: Vec<f32>,
    dirty: bool,
    buf: Vec<f32>,
    wpos: usize,
    rpos: usize,
    offset: usize,
    stage: Stage,
    env: f32,
}

impl Voice {
    fn new(k: usize) -> Voice {
        Voice {
            active: false,
            cur_pitch: 57.0,
            target_pitch: 57.0,
            pitch_step: 0.0,
            pitch_ticks: 0,
            cur_vowel: 0.5,
            target_vowel: 0.5,
            vowel_step: 0.0,
            vowel_ticks: 0,
            ramp_counter: 0,
            voice: 0.5,
            vib_phase: (SINE * k / MAX_UNISON) as f32,
            jitter: 4.0,
            jitter_count: 0,
            rng: 12345 + k as u32 * 7919,
            grain: vec![0.0; 3840],
            dirty: true,
            buf: vec![0.0; OVERLAP],
            wpos: 0,
            rpos: 0,
            offset: 0,
            stage: Stage::Idle,
            env: 0.0,
        }
    }
    fn sounding(&self) -> bool {
        self.active || self.stage == Stage::Release
    }
    fn rand(&mut self) -> f32 {
        self.rng = self.rng.wrapping_mul(1103515245).wrapping_add(12345);
        ((self.rng >> 16) & 0x7fff) as f32 / 32768.0
    }
    fn ramp(eff: f32) -> i32 {
        if eff > 0.5 {
            RAMP_TICKS + ((eff - 0.5) * 180.0) as i32
        } else {
            RAMP_TICKS
        }
    }
    fn set_pitch(&mut self, note: f32, glide: f32) {
        if glide < 0.001 {
            self.cur_pitch = note;
            self.pitch_ticks = 0;
        } else {
            let n = Self::ramp(glide);
            self.pitch_step = (note - self.cur_pitch) / n as f32;
            self.pitch_ticks = n;
        }
        self.target_pitch = note;
    }
    fn set_vowel(&mut self, v: f32, glide: f32) {
        let v = v.clamp(0.0, 1.0);
        if glide < 0.001 {
            self.cur_vowel = v;
            self.vowel_ticks = 0;
        } else {
            let n = Self::ramp(glide);
            self.vowel_step = (v - self.cur_vowel) / n as f32;
            self.vowel_ticks = n;
        }
        self.target_vowel = v;
    }
    fn note_on(&mut self, note: f32, s: &Settings) {
        let was = self.active;
        self.active = true;
        self.set_pitch(note, s.glide);
        if !was {
            self.cur_pitch = note;
            self.pitch_ticks = 0;
            self.dirty = true;
            self.wpos = self.rpos;
            self.offset = 0;
        }
        self.stage = Stage::Attack;
    }
    fn note_off(&mut self) {
        self.stage = Stage::Release;
        self.active = false;
    }
    fn env_tick(&mut self, s: &Settings, sr: f32) -> f32 {
        match self.stage {
            Stage::Attack => {
                self.env += 1.0 / (s.attack.max(ANTICLICK) * sr);
                if self.env >= 1.0 {
                    self.env = 1.0;
                    self.stage = if s.decay > 0.0 { Stage::Decay } else { Stage::Sustain };
                }
            }
            Stage::Decay => {
                self.env -= (1.0 - s.sustain) / (s.decay * sr);
                if self.env <= s.sustain {
                    self.env = s.sustain;
                    self.stage = Stage::Sustain;
                }
            }
            Stage::Release => {
                self.env -= 1.0 / (s.release.max(ANTICLICK) * sr);
                if self.env <= 0.0 {
                    self.env = 0.0;
                    self.stage = Stage::Idle;
                }
            }
            _ => {}
        }
        self.env
    }
    fn portamento(&mut self) {
        // the ramp advances every tick of a 10-sample clock, as MonkSynth's
        self.ramp_counter -= 1;
        if self.ramp_counter > 0 {
            return;
        }
        self.ramp_counter = 10;
        if self.pitch_ticks > 0 {
            self.pitch_ticks -= 1;
            self.cur_pitch += self.pitch_step;
            if self.pitch_ticks == 0 {
                self.cur_pitch = self.target_pitch;
            }
        }
        if self.vowel_ticks > 0 {
            self.vowel_ticks -= 1;
            self.cur_vowel += self.vowel_step;
            if self.vowel_ticks == 0 {
                self.cur_vowel = self.target_vowel;
            }
        }
    }
    fn vibrato(&mut self, t: &Tables, s: &Settings, sr: f32) -> f32 {
        let scale = 4f32.powf(s.vib_rate * 2.0 - 1.0);
        let rate = (s.vibrato * 0.2 + 1.0) * self.jitter * scale;
        self.vib_phase += rate / (sr / SINE as f32);
        if !(self.vib_phase < SINE as f32) {
            self.vib_phase %= SINE as f32;
            if !self.vib_phase.is_finite() {
                self.vib_phase = 0.0;
            }
        }
        self.jitter_count += 1;
        if self.jitter_count >= (sr / 44100.0 * 4586.0).max(1.0) as u32 {
            self.jitter_count = 0;
            self.jitter = self.rand() * 2.0 + 5.0;
        }
        // MonkSynth adds 0.2 so there is always a slight waver; 0 here means none
        if s.vibrato <= 0.0 {
            return 0.0;
        }
        (s.vibrato + 0.2) * t.sine[self.vib_phase as usize % SINE]
    }
    fn grain(&mut self, t: &Tables, s: &Settings, sr: f32) {
        let n = t.grain_len;
        let scale = self.voice * 0.5 + 0.75;
        let f: [f32; NF] = std::array::from_fn(|k| t.formant(k, self.cur_vowel) * scale);
        let dl = t.decay.len();
        for i in 0..n {
            let tt = i as f32 / sr;
            let mut x = 0.0;
            for k in 0..NF {
                let si = ((f[k] * tt * SINE as f32) as usize) % SINE;
                let di = (BW[k] * i as f32 / 50.0) as usize;
                x += t.sine[si] * if di < dl { t.decay[di] } else { 0.0 };
            }
            x += t.breath[i] * s.breath;
            self.grain[i] = x * t.window[i];
        }
        self.dirty = false;
    }
    fn render(&mut self, out: &mut [f32], t: &Tables, s: &Settings, sr: f32, bend: f32) {
        for _ in 0..out.len() {
            if self.sounding() {
                self.portamento();
                let vib = self.vibrato(t, s, sr);
                let pitch = (self.cur_pitch + bend + vib).clamp(0.0, 150.0) - 12.0;
                let freq = 2f32.powf((pitch * 32.0) as i32 as f32 / 384.0) * 8.175799;
                let period = ((sr / freq).max(1.0)) as usize;
                if self.offset >= period || self.dirty {
                    self.grain(t, s, sr);
                    self.wpos = (self.wpos + self.offset) % OVERLAP;
                    for i in 0..t.grain_len {
                        self.buf[(self.wpos + i) % OVERLAP] += self.grain[i];
                    }
                    self.offset = 0;
                }
            }
            self.offset += 1;
        }
        for o in out.iter_mut() {
            let x = std::mem::take(&mut self.buf[self.rpos]);
            self.rpos = (self.rpos + 1) % OVERLAP;
            *o = x * self.env_tick(s, sr);
        }
    }
}

#[derive(Clone, Copy, Default)]
struct Settings {
    glide: f32,
    vibrato: f32,
    vib_rate: f32,
    breath: f32,
    attack: f32,
    decay: f32,
    sustain: f32,
    release: f32,
}

/// MonkSynth's stereo echo: two taps (13653 and 17570 samples at 44.1 kHz, scaled by the rate),
/// smoothly retimed, the input and the fed-back tap written scaled by the mix.
struct Echo {
    l: Vec<f32>,
    r: Vec<f32>,
    w: usize,
    cur: [f32; 2],
    target: [f32; 2],
    coeff: f32,
}

impl Echo {
    const SIZE: usize = 96000;
    fn new(sr: f32) -> Echo {
        let mut e = Echo { l: vec![0.0; Self::SIZE], r: vec![0.0; Self::SIZE], w: 0, cur: [0.0; 2], target: [0.0; 2], coeff: 1.0 / (0.05 * sr) };
        e.retime(0.5, sr);
        e.cur = e.target;
        e
    }
    fn retime(&mut self, rate: f32, sr: f32) {
        let s = sr / 44100.0 * (0.1 + rate.clamp(0.0, 1.0) * 1.9);
        self.target = [(13653.0 * s).min(Self::SIZE as f32 - 1.0), (17570.0 * s).min(Self::SIZE as f32 - 1.0)];
    }
    fn tap(buf: &[f32], w: usize, d: f32) -> f32 {
        let rd = w as f32 - d;
        let i = rd.floor();
        let fr = rd - i;
        let n = Self::SIZE as i64;
        let i = ((i as i64 % n + n) % n) as usize;
        buf[i] * (1.0 - fr) + buf[(i + 1) % Self::SIZE] * fr
    }
    fn run(&mut self, x: f32, mix: f32) -> (f32, f32) {
        for k in 0..2 {
            self.cur[k] += self.coeff * (self.target[k] - self.cur[k]);
        }
        let tl = Self::tap(&self.l, self.w, self.cur[0]);
        let tr = Self::tap(&self.r, self.w, self.cur[1]);
        self.l[self.w] = (tl * 0.5 + x) * mix;
        self.r[self.w] = (tr * 0.5 + x) * mix;
        self.w = (self.w + 1) % Self::SIZE;
        (x + tl, x + tr)
    }
}

pub struct Monk {
    params: Params,
    rate: f32,
    tables: Tables,
    voices: Vec<Voice>,
    stack: Vec<u8>,
    s: Settings,
    echo: Echo,
    room: Room,
    bend: f32,
    vol_cc: f32,
}

impl Monk {
    pub fn new(rate: f32) -> Monk {
        let mut m = Monk {
            params: Params::new(PARAMS),
            rate,
            tables: Tables::new(rate),
            voices: (0..MAX_UNISON).map(Voice::new).collect(),
            stack: Vec::new(),
            s: Settings::default(),
            echo: Echo::new(rate),
            room: Room::new(rate, 1.0),
            bend: 0.0,
            vol_cc: 1.0,
        };
        m.update();
        m
    }
    /// The note sounding now (the newest held key), for the panel's animated monk.
    pub fn sounding(&self) -> Option<u8> {
        self.stack.last().copied()
    }
    /// A preset by name, its settings applied.
    pub fn preset(name: &str, rate: f32) -> Option<Monk> {
        let (_, set) = PRESETS.iter().find(|x| x.0 == name)?;
        let mut m = Monk::new(rate);
        for &(id, v) in set.iter() {
            m.set(id, v);
        }
        Some(m)
    }
    fn p(&self, id: u32) -> f32 {
        self.params.get(id)
    }
    fn unison(&self) -> usize {
        (self.p(p::VOICES).round() as usize).clamp(1, MAX_UNISON)
    }
    fn update(&mut self) {
        self.s = Settings {
            glide: self.p(p::GLIDE),
            vibrato: self.p(p::VIBRATO),
            vib_rate: self.p(p::VIB_RATE),
            breath: self.p(p::BREATH),
            attack: self.p(p::ATTACK),
            decay: self.p(p::DECAY),
            sustain: self.p(p::SUSTAIN),
            release: self.p(p::RELEASE),
        };
        self.echo.retime(self.p(p::ECHO_RATE), self.rate);
        self.room.feedback = 0.8;
        let n = self.unison();
        let (base, spread, vowel, glide) = (self.p(p::VOICE), self.p(p::SPREAD), self.p(p::VOWEL), self.s.glide);
        for (i, v) in self.voices.iter_mut().enumerate().take(n) {
            let off = if n > 1 { spread * (i as f32 / (n - 1) as f32 * 2.0 - 1.0) } else { 0.0 };
            v.voice = (base + off).clamp(0.0, 1.0);
            v.set_vowel(vowel, glide);
        }
        if let Some(&top) = self.stack.last() {
            self.pitch_all(top, false);
        }
    }
    fn pitch_all(&mut self, note: u8, trigger: bool) {
        let n = self.unison();
        let det = self.p(p::DETUNE);
        let s = self.s;
        for (i, v) in self.voices.iter_mut().enumerate().take(n) {
            let off = if n > 1 { det * (i as f32 / (n - 1) as f32 * 2.0 - 1.0) / 100.0 } else { 0.0 };
            let nn = note as f32 + off;
            if trigger {
                v.note_on(nn, &s);
            } else {
                v.set_pitch(nn, s.glide);
            }
        }
    }
}

impl Plugin for Monk {
    fn params(&self) -> &[Param] {
        PARAMS
    }
    fn get(&self, id: u32) -> f32 {
        self.params.get(id)
    }
    fn set(&mut self, id: u32, v: f32) {
        if self.params.set(id, v) {
            self.update();
        }
    }
    fn reset(&mut self) {
        self.stack.clear();
        self.voices = (0..MAX_UNISON).map(Voice::new).collect();
        self.echo = Echo::new(self.rate);
        self.room.reset();
        self.update();
    }
    fn tail(&self) -> f32 {
        4.0
    }
}

impl Instrument for Monk {
    fn as_any_mut(&mut self) -> Option<&mut dyn std::any::Any> {
        Some(self)
    }
    fn as_any(&self) -> Option<&dyn std::any::Any> {
        Some(self)
    }
    fn note_on(&mut self, pitch: u8, velocity: u8) {
        if velocity == 0 {
            return self.note_off(pitch);
        }
        self.stack.retain(|&n| n != pitch);
        self.stack.push(pitch);
        // legato (a held note under it) glides; a fresh note starts the envelope
        let legato = self.stack.len() > 1 && self.voices[0].active;
        self.pitch_all(pitch, !legato);
    }
    fn note_off(&mut self, pitch: u8) {
        let top = self.stack.last() == Some(&pitch);
        self.stack.retain(|&n| n != pitch);
        if !top {
            return;
        }
        match self.stack.last() {
            Some(&n) => self.pitch_all(n, false),
            None => self.voices.iter_mut().filter(|v| v.active).for_each(|v| v.note_off()),
        }
    }
    fn controller(&mut self, cc: u8, value: u8) {
        match cc {
            1 => self.set(p::VIBRATO, value as f32 / 127.0),
            7 => self.vol_cc = value as f32 / 127.0,
            120 | 123 => {
                self.stack.clear();
                self.voices.iter_mut().filter(|v| v.active).for_each(|v| v.note_off());
            }
            _ => {}
        }
    }
    fn pitch_bend(&mut self, value: i16) {
        self.bend = value as f32 / 8192.0 * 2.0;
    }
    fn render(&mut self, left: &mut [f32], right: &mut [f32]) {
        let n = left.len().min(right.len());
        let gain = lg_dsp::db_to_gain(self.p(p::VOLUME)) * self.vol_cc * 0.12;
        let (mix, rev) = (self.p(p::ECHO_MIX), self.p(p::REVERB));
        let mut mono = [0.0f32; CHUNK];
        let mut tmp = [0.0f32; CHUNK];
        let mut sl = [0.0f32; CHUNK];
        let mut sr = [0.0f32; CHUNK];
        let uni = self.unison();
        let vg = 1.0 / (uni as f32).sqrt();
        let mut pos = 0;
        while pos < n {
            let m = (n - pos).min(CHUNK);
            mono[..m].fill(0.0);
            for (i, v) in self.voices.iter_mut().enumerate() {
                if i >= uni && !v.sounding() {
                    continue;
                }
                v.render(&mut tmp[..m], &self.tables, &self.s, self.rate, self.bend);
                for k in 0..m {
                    mono[k] += tmp[k] * vg;
                }
            }
            for k in 0..m {
                let (a, b) = self.echo.run(mono[k], mix);
                sl[k] = a;
                sr[k] = b;
            }
            self.room.process(&mut sl[..m], &mut sr[..m], rev);
            for k in 0..m {
                left[pos + k] += sl[k] * gain;
                right[pos + k] += sr[k] * gain;
            }
            pos += m;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn energy(m: &mut Monk) -> (f32, Vec<f32>) {
        m.note_on(48, 100);
        let mut l = vec![0.0; 22050];
        let mut r = vec![0.0; 22050];
        m.render(&mut l, &mut r);
        (l.iter().map(|x| x * x).sum::<f32>(), l)
    }

    #[test]
    fn a_note_chants() {
        let mut m = Monk::new(44100.0);
        let (e, l) = energy(&mut m);
        assert!(e > 1.0, "silent: {e}");
        assert!(l.iter().all(|x| x.is_finite() && x.abs() < 4.0));
    }

    #[test]
    fn the_vowel_and_voices_change_the_sound() {
        let mut a = Monk::new(44100.0);
        let (_, la) = energy(&mut a);
        let mut b = Monk::new(44100.0);
        b.set(p::VOWEL, 0.0);
        let (_, lb) = energy(&mut b);
        let mut c = Monk::new(44100.0);
        c.set(p::VOICES, 4.0);
        let (_, lc) = energy(&mut c);
        let diff = |x: &[f32], y: &[f32]| x.iter().zip(y).map(|(a, b)| (a - b).abs()).sum::<f32>();
        assert!(diff(&la, &lb) > 1.0);
        assert!(diff(&la, &lc) > 1.0);
        assert!(PRESETS.iter().all(|x| Monk::preset(x.0, 44100.0).is_some()));
    }
}
