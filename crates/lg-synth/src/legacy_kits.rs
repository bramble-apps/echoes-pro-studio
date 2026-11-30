//! The legacy Drum Kits' orchestral and Latin kits: synthesised percussion on the General MIDI
//! drum map. Membranes (concert bass drum, timpani, congas, bongos, timbales) are decaying
//! modes with a pitch drop at the strike; metals (cymbals, gong, triangle, cowbell, agogo)
//! inharmonic modes and banded noise; shakers and scrapers (maracas, cabasa, guiro) filtered
//! noise bursts. Both kits share GM's Latin percussion keys (60–81); below that the Orchestral Kit
//! has concert bass drum, orchestral snare, timpani on the tom keys, hand and suspended cymbals
//! and a tam-tam, the Latin Kit a light kit with timbale-like toms.

use crate::dsp::{Rng, Svf, SvfMode};
use lg_dsp::{Instrument, Param, Plugin, Unit};

pub const KITS: &[&str] = &["Orchestral Kit", "Latin Kit"];

pub static PARAMS: &[Param] = &[Param::menu(0, "Kit", KITS, 0.0), Param::new(1, "Volume", -40.0, 12.0, 0.0, Unit::Db)];

/// One sound: decaying modes (Hz, level, T60 s), banded noise (level, centre Hz, Q, T60 s),
/// the strike's pitch drop (ratio at the start) and repeats (count, ms apart: a guiro's scrape).
#[derive(Clone, Copy, Debug, Default)]
pub struct Hit {
    pub modes: [(f32, f32, f32); 6],
    pub noise: (f32, f32, f32, f32),
    pub drop: f32,
    pub repeats: (u8, f32),
    /// Keys this one silences (open hi-hat by closed, open triangle by muted).
    pub chokes: [u8; 2],
}

fn membrane(f: f32, t60: f32, ratios: &[f32], noise: f32, ncentre: f32) -> Hit {
    let mut h = Hit { drop: 1.25, ..Hit::default() };
    for (k, r) in ratios.iter().take(6).enumerate() {
        h.modes[k] = (f * r, 1.0 / (1.0 + k as f32 * 0.8), t60 / (1.0 + k as f32 * 0.5));
    }
    h.noise = (noise, ncentre, 0.8, t60 * 0.3);
    h
}

fn metal(f: f32, ratios: &[f32], t60: f32, noise: f32, ncentre: f32, nt60: f32) -> Hit {
    let mut h = Hit { drop: 1.0, ..Hit::default() };
    for (k, r) in ratios.iter().take(6).enumerate() {
        h.modes[k] = (f * r, 0.8 / (1.0 + k as f32 * 0.4), t60 / (1.0 + k as f32 * 0.3));
    }
    h.noise = (noise, ncentre, 0.6, nt60);
    h
}

fn noise(level: f32, centre: f32, q: f32, t60: f32) -> Hit {
    Hit { noise: (level, centre, q, t60), drop: 1.0, ..Hit::default() }
}

/// Timpani: the kettle pulls the membrane's modes near a harmonic series.
const TIMPANI: &[f32] = &[1.0, 1.5, 1.98, 2.44, 2.9];
const CONGA: &[f32] = &[1.0, 1.6, 2.3];
const SHELL: &[f32] = &[1.0, 1.5, 2.4, 3.5, 4.6];

/// The hit a key plays in a kit (0 Orchestral, 1 Latin); None for keys outside the map.
pub fn hit(kit: u8, note: u8) -> Option<Hit> {
    let hz = |n: u8| lg_dsp::midi_hz(n as f32);
    let h = match note {
        // GM Latin percussion (both kits)
        56 => metal(587.0, &[1.0, 1.44, 2.0, 2.88], 0.35, 0.1, 3000.0, 0.05),
        60 => membrane(400.0, 0.18, CONGA, 0.3, 3000.0),
        61 => membrane(300.0, 0.2, CONGA, 0.3, 2500.0),
        62 => membrane(330.0, 0.06, CONGA, 0.6, 2500.0),
        63 => membrane(330.0, 0.35, CONGA, 0.2, 2500.0),
        64 => membrane(230.0, 0.4, CONGA, 0.2, 2000.0),
        65 => Hit { noise: (0.3, 4000.0, 0.8, 0.15), ..metal(520.0, SHELL, 0.45, 0.0, 0.0, 0.0) },
        66 => Hit { noise: (0.3, 3500.0, 0.8, 0.15), ..metal(400.0, SHELL, 0.5, 0.0, 0.0, 0.0) },
        67 => metal(950.0, &[1.0, 2.6, 4.2], 0.6, 0.0, 0.0, 0.0),
        68 => metal(700.0, &[1.0, 2.6, 4.2], 0.6, 0.0, 0.0, 0.0),
        69 => noise(0.8, 6000.0, 1.5, 0.08),
        70 => noise(0.7, 9000.0, 2.0, 0.05),
        71 => Hit { repeats: (3, 30.0), ..metal(2200.0, &[1.0], 0.04, 0.1, 2200.0, 0.04) },
        72 => Hit { repeats: (10, 30.0), ..metal(2200.0, &[1.0], 0.04, 0.1, 2200.0, 0.04) },
        73 => Hit { repeats: (4, 20.0), ..noise(0.8, 3000.0, 3.0, 0.015) },
        74 => Hit { repeats: (14, 20.0), ..noise(0.8, 3000.0, 3.0, 0.015) },
        75 => metal(2500.0, &[1.0], 0.05, 0.0, 0.0, 0.0),
        76 => metal(1800.0, &[1.0, 2.9], 0.07, 0.05, 2000.0, 0.02),
        77 => metal(1300.0, &[1.0, 2.9], 0.08, 0.05, 1500.0, 0.02),
        // cuica: a rubbed stick; the pitch slides down from well above
        78 => Hit { drop: 1.8, ..membrane(500.0, 0.12, &[1.0], 0.0, 0.0) },
        79 => Hit { drop: 1.6, ..membrane(700.0, 0.3, &[1.0], 0.0, 0.0) },
        80 => Hit { chokes: [81, 0], ..metal(1200.0, &[1.0, 2.76, 5.4, 8.9], 0.15, 0.0, 0.0, 0.0) },
        81 => metal(1200.0, &[1.0, 2.76, 5.4, 8.9], 3.0, 0.05, 8000.0, 0.5),
        // the kits' own keys
        _ if kit == 0 => match note {
            35 | 36 => membrane(45.0, 1.8, &[1.0, 1.5, 2.1], 0.15, 200.0),
            37 => metal(900.0, &[1.0, 2.3], 0.05, 0.3, 3000.0, 0.03),
            38 | 40 => Hit { noise: (0.9, 4500.0, 0.7, 0.3), ..membrane(190.0, 0.15, &[1.0, 1.6], 0.0, 0.0) },
            39 => noise(0.9, 1500.0, 1.0, 0.15),
            // timpani on the tom keys, at the key's own pitch
            41 | 43 | 45 | 47 | 48 | 50 => Hit { drop: 1.02, ..membrane(hz(note), 2.5, TIMPANI, 0.1, 400.0) },
            42 | 44 => Hit { chokes: [46, 0], ..noise(0.6, 9000.0, 1.0, 0.06) },
            46 => noise(0.6, 9000.0, 1.0, 0.6),
            // hand (clash) cymbals and the suspended cymbal (rolls on the ride keys)
            49 | 57 => metal(420.0, &[1.0, 1.59, 2.14, 2.65, 3.17], 2.0, 1.0, 6000.0, 2.5),
            51 | 59 => metal(560.0, &[1.0, 1.47, 2.09, 2.56], 2.5, 0.6, 8000.0, 3.0),
            // tam-tam: low, dense and long
            52 => metal(70.0, &[1.0, 1.41, 1.73, 2.24, 2.83, 3.46], 6.0, 0.5, 1500.0, 5.0),
            53 => metal(1200.0, &[1.0, 2.76, 5.4, 8.9], 3.0, 0.0, 0.0, 0.0),
            54 => Hit { repeats: (3, 12.0), ..noise(0.6, 7000.0, 2.0, 0.12) },
            55 => metal(700.0, &[1.0, 1.6, 2.3], 1.0, 0.8, 7000.0, 1.2),
            58 => Hit { repeats: (12, 25.0), ..metal(1500.0, &[1.0, 2.2], 0.03, 0.2, 2500.0, 0.03) },
            _ => return None,
        },
        _ => match note {
            35 | 36 => Hit { noise: (0.2, 2500.0, 0.8, 0.02), ..membrane(55.0, 0.4, &[1.0, 1.6], 0.0, 0.0) },
            37 => metal(1800.0, &[1.0], 0.04, 0.3, 3000.0, 0.03),
            38 | 40 => Hit { noise: (0.8, 5000.0, 0.7, 0.18), ..membrane(220.0, 0.12, &[1.0, 1.6], 0.0, 0.0) },
            39 => noise(0.9, 1500.0, 1.0, 0.15),
            41 | 43 | 45 | 47 | 48 | 50 => Hit { noise: (0.2, 3500.0, 0.8, 0.1), ..metal(hz(note + 12), SHELL, 0.4, 0.0, 0.0, 0.0) },
            42 | 44 => Hit { chokes: [46, 0], ..noise(0.6, 9000.0, 1.0, 0.05) },
            46 => noise(0.6, 9000.0, 1.0, 0.5),
            49 | 52 | 55 | 57 => metal(450.0, &[1.0, 1.59, 2.14, 2.65], 1.5, 0.9, 6500.0, 1.8),
            51 | 53 | 59 => metal(600.0, &[1.0, 1.47, 2.09], 1.8, 0.4, 8000.0, 1.5),
            54 => Hit { repeats: (3, 12.0), ..noise(0.6, 7000.0, 2.0, 0.12) },
            58 => Hit { repeats: (12, 25.0), ..metal(1500.0, &[1.0, 2.2], 0.03, 0.2, 2500.0, 0.03) },
            _ => return None,
        },
    };
    Some(h)
}

#[derive(Clone, Copy)]
struct V {
    on: bool,
    note: u8,
    hit: Hit,
    amp: [f32; 6],
    phase: [f32; 6],
    coef: [f32; 6],
    namp: f32,
    ncoef: f32,
    bp: Svf,
    bend: f32,
    bend_coef: f32,
    age: u32,
    rep_left: u8,
    rep_next: u32,
    vel: f32,
    fade: f32,
}

pub struct LegacyPercussion {
    vals: [f32; 2],
    rate: f32,
    voices: Vec<V>,
    rng: Rng,
}

fn t60_coef(t: f32, rate: f32) -> f32 {
    if t <= 0.0 { 0.0 } else { (-6.907_755 / (t * rate)).exp() }
}

impl LegacyPercussion {
    pub fn new(rate: f32) -> LegacyPercussion {
        let blank = V { on: false, note: 0, hit: Hit::default(), amp: [0.0; 6], phase: [0.0; 6], coef: [0.0; 6], namp: 0.0, ncoef: 0.0, bp: Svf::default(), bend: 1.0, bend_coef: 1.0, age: 0, rep_left: 0, rep_next: 0, vel: 0.0, fade: 1.0 };
        LegacyPercussion { vals: [0.0, 0.0], rate, voices: vec![blank; 24], rng: Rng::new(4242) }
    }
    pub fn kit(&self) -> u8 {
        self.vals[0].round() as u8
    }
    fn strike(rate: f32, v: &mut V) {
        let h = v.hit;
        for k in 0..6 {
            v.amp[k] = h.modes[k].1 * v.vel;
            v.coef[k] = t60_coef(h.modes[k].2, rate);
        }
        v.namp = h.noise.0 * v.vel;
        v.ncoef = t60_coef(h.noise.3, rate);
    }
}

impl Plugin for LegacyPercussion {
    fn params(&self) -> &[Param] {
        PARAMS
    }
    fn get(&self, id: u32) -> f32 {
        self.vals.get(id as usize).copied().unwrap_or(0.0)
    }
    fn set(&mut self, id: u32, v: f32) {
        if let Some(p) = PARAMS.iter().find(|p| p.id == id) {
            self.vals[id as usize] = v.clamp(p.min, p.max);
        }
    }
    fn reset(&mut self) {
        for v in &mut self.voices {
            v.on = false;
        }
    }
    fn tail(&self) -> f32 {
        6.0
    }
}

impl Instrument for LegacyPercussion {
    fn note_on(&mut self, pitch: u8, velocity: u8) {
        if velocity == 0 {
            return;
        }
        let Some(h) = hit(self.kit(), pitch) else { return };
        for c in h.chokes.iter().filter(|c| **c > 0) {
            for v in self.voices.iter_mut().filter(|v| v.on && v.note == *c) {
                v.fade = 0.995;
            }
        }
        let i = self.voices.iter().position(|v| !v.on).unwrap_or_else(|| self.voices.iter().enumerate().max_by_key(|(_, v)| v.age).map(|(i, _)| i).unwrap_or(0));
        let vel = (velocity as f32 / 127.0).powf(1.5);
        let rate = self.rate;
        let v = &mut self.voices[i];
        *v = V { on: true, note: pitch, hit: h, age: 0, vel, fade: 1.0, rep_left: h.repeats.0.saturating_sub(1), rep_next: (h.repeats.1 * 0.001 * rate) as u32, bend: h.drop.max(1.0), bend_coef: t60_coef(0.03, rate), bp: Svf::new(SvfMode::Band, h.noise.1.clamp(40.0, rate * 0.45), h.noise.2.max(0.3), rate), ..*v };
        for k in 0..6 {
            v.phase[k] = 0.0;
        }
        LegacyPercussion::strike(rate, v);
    }
    fn note_off(&mut self, _pitch: u8) {}
    fn render(&mut self, left: &mut [f32], right: &mut [f32]) {
        let gain = 0.35 * 10f32.powf(self.vals[1] / 20.0);
        let rate = self.rate;
        let tau = std::f32::consts::TAU / rate;
        for v in self.voices.iter_mut().filter(|v| v.on) {
            let pan = ((v.note as f32 - 60.0) / 30.0).clamp(-0.6, 0.6);
            let (pl, pr) = ((1.0 - pan).sqrt() * 0.75, (1.0 + pan).sqrt() * 0.75);
            let mut peak = 0.0f32;
            for i in 0..left.len() {
                let b = v.bend;
                v.bend = 1.0 + (v.bend - 1.0) * v.bend_coef;
                let mut x = 0.0;
                for k in 0..6 {
                    if v.amp[k] > 1e-6 {
                        x += v.amp[k] * v.phase[k].sin();
                        v.phase[k] = (v.phase[k] + tau * v.hit.modes[k].0 * b) % std::f32::consts::TAU;
                        v.amp[k] *= v.coef[k];
                    }
                }
                if v.namp > 1e-6 {
                    x += v.bp.run_bp_norm(self.rng.bipolar()) * v.namp;
                    v.namp *= v.ncoef;
                }
                if v.fade < 1.0 {
                    v.fade *= 0.995;
                    x *= v.fade;
                }
                v.age += 1;
                if v.rep_left > 0 && v.age >= v.rep_next {
                    v.rep_left -= 1;
                    v.rep_next = v.age + (v.hit.repeats.1 * 0.001 * rate) as u32;
                    LegacyPercussion::strike(rate, v);
                }
                let y = x * gain;
                peak = peak.max(y.abs());
                left[i] += y * pl;
                right[i] += y * pr;
            }
            if (peak < 1e-5 && v.rep_left == 0 && v.age > (rate * 0.01) as u32) || v.fade < 1e-4 {
                v.on = false;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn play(kit: u8, note: u8, secs: f32) -> Vec<f32> {
        let mut p = LegacyPercussion::new(48000.0);
        p.set(0, kit as f32);
        p.note_on(note, 110);
        let n = (48000.0 * secs) as usize;
        let (mut l, mut r) = (vec![0.0; n], vec![0.0; n]);
        for (a, b) in l.chunks_mut(256).zip(r.chunks_mut(256)) {
            p.render(a, b);
        }
        l
    }
    fn rms(x: &[f32]) -> f32 {
        (x.iter().map(|v| v * v).sum::<f32>() / x.len().max(1) as f32).sqrt()
    }
    /// Zero crossings per second over a stretch (a rough pitch).
    fn crossings(x: &[f32]) -> f32 {
        x.windows(2).filter(|w| w[0] <= 0.0 && w[1] > 0.0).count() as f32 / (x.len() as f32 / 48000.0)
    }

    #[test]
    fn both_kits_play_the_gm_latin_keys_and_their_own_keys() {
        for kit in 0..2u8 {
            for n in [35u8, 36, 38, 41, 42, 46, 49, 51, 56, 60, 61, 62, 63, 64, 65, 66, 67, 68, 69, 70, 71, 72, 73, 74, 75, 76, 77, 78, 79, 80, 81] {
                let x = play(kit, n, 0.3);
                assert!(rms(&x) > 1e-4, "kit {kit} key {n} silent");
                assert!(x.iter().all(|v| v.is_finite() && v.abs() < 2.0), "kit {kit} key {n}");
            }
        }
    }

    #[test]
    fn orchestral_timpani_follow_the_key_and_ring() {
        // timpani on the tom keys: higher key, higher pitch; a long ring
        let lo = play(0, 41, 1.5);
        let hi = play(0, 48, 1.5);
        assert!(crossings(&hi[24000..48000]) > crossings(&lo[24000..48000]) * 1.2);
        assert!(rms(&lo[48000..72000]) > 1e-3);
        // the Latin kit's tom keys are short timbale-like shells
        let lat = play(1, 41, 1.5);
        assert!(rms(&lat[48000..72000]) < rms(&lo[48000..72000]) * 0.2);
    }

    #[test]
    fn guiro_scrapes_and_closed_hat_chokes_open() {
        // the long guiro keeps sounding where the short one has stopped
        let short = play(1, 73, 0.4);
        let long = play(1, 74, 0.4);
        assert!(rms(&long[9600..14400]) > rms(&short[9600..14400]) * 3.0);
        let mut p = LegacyPercussion::new(48000.0);
        p.note_on(46, 110);
        let (mut l, mut r) = (vec![0.0; 2400], vec![0.0; 2400]);
        p.render(&mut l, &mut r);
        p.note_on(42, 110);
        let (mut l, mut r) = (vec![0.0; 9600], vec![0.0; 9600]);
        p.render(&mut l, &mut r);
        assert!(!p.voices.iter().any(|v| v.on && v.note == 46));
    }
}
