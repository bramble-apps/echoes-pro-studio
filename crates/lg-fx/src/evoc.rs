//! EVOC 20 Filterbank and EVOC 20 TrackOscillator, with the guide's controls.
//!
//! - Filterbank: two banks (A and B) of up to 20 band-pass filters between Low and High
//!   Frequency, a level fader per band, Formant Shift, Lowest (BP / HP) and Highest (BP / LP),
//!   Resonance, Boost A / B, Slope (6 / 12 dB), Fade A↔B, a Shift LFO and a Fade LFO (rate,
//!   waveform, intensity), Overdrive, Level, Stereo Width.
//! - TrackOscillator: a vocoder whose analysis is the track's input and whose synthesis source
//!   is the input itself or the tracking oscillator (a two-operator FM oscillator following the
//!   input's pitch, quantised to a root / scale with strength and glide, Max Track); Attack,
//!   Release, Freeze, Bands; U/V detection (Sensitivity, Noise / Noise + Synth / Blend, Level);
//!   Formant Stretch / Shift, Resonance, Low / High Frequency, Lowest / Highest; an LFO for
//!   formant shift and pitch (vibrato); Signal (Vocoder / Synthesis / Analysis), Level, Stereo
//!   Width. Side-chain inputs aren't available in Studio, so SideChain falls back to Track, as
//!   Logic does with no side chain assigned.
//!
//! Filterbank and TrackOscillator use Logic's float indices for the controls the verified maps
//! tie (2026-11-10); the rest are our own ids from 1000 (a project keeps Logic's floats for
//! them).

use crate::convolve::{Fft, C};
use crate::kit::{Svf, yin};
use crate::util::{Follower, Noise, Phase, Smooth, Values, beats_hz, db, plugin_impl, sine01, sync_index_beats, tri};
use lg_dsp::{Effect, Param, Unit};

const B: u32 = 1000;
const MAXB: usize = 20;
/// Stereo Mode: s/s keeps a filter bank per channel; m/s sums a stereo input to mono first.
const STEREO_MODES: &[&str] = &["s/s", "m/s"];
/// The TrackOscillator's pitch trackers.
const TRACK_MODES: &[&str] = &["Old (FFT)", "Cepstrum", "AKF"];
const WAVES: &[&str] = &["Triangle", "Saw Down", "Saw Up", "Square", "Square (Unipolar)", "Sample & Hold", "Smooth Random"];

/// An LFO rate: positive values are free, in Hz; negative values are tempo-synced note values
/// (Logic's sync index, as AutoFilter and Tremolo keep them): the rate field's left side.
pub fn lfo_hz(r: f32, bpm: f64) -> f32 {
    if r < 0.0 { beats_hz(sync_index_beats(r), bpm) } else { r.max(0.01) }
}

/// One LFO sample. `hold` = (current random value, last phase, next random value).
fn lfo_wave(w: usize, p: f32, hold: &mut (f32, f32, f32), noise: &mut Noise) -> f32 {
    match w {
        0 => tri(p),
        1 => 1.0 - 2.0 * p,
        2 => 2.0 * p - 1.0,
        3 => if p < 0.5 { 1.0 } else { -1.0 },
        4 => if p < 0.5 { 1.0 } else { 0.0 },
        _ => {
            if p < hold.1 {
                hold.0 = hold.2;
                hold.2 = noise.next();
            }
            hold.1 = p;
            if w == 5 {
                hold.2
            } else {
                // Smooth Random glides from the last value to the next over one cycle
                let t = p * p * (3.0 - 2.0 * p);
                hold.0 + (hold.2 - hold.0) * t
            }
        }
    }
}

/// TrackOscillator Stereo Width: band k's (left, right) gains. 0 centres every band, the
/// middle spreads them left to right in ascending order, Full alternates left and right.
fn band_lr(k: usize, nb: usize, width: f32) -> (f32, f32) {
    let asc = if nb > 1 { -1.0 + 2.0 * k as f32 / (nb - 1) as f32 } else { 0.0 };
    let alt = if k % 2 == 0 { -1.0 } else { 1.0 };
    let pan = if width <= 0.5 { asc * width * 2.0 } else { asc + (alt - asc) * (width - 0.5) * 2.0 };
    ((1.0 - pan).min(1.0), (1.0 + pan).min(1.0))
}

/// Band centre frequencies between lo and hi, shifted by `shift` octaves and stretched.
fn centres(n: usize, lo: f32, hi: f32, shift: f32, stretch: f32, rate: f32) -> Vec<f32> {
    let n = n.clamp(1, MAXB);
    let (lo, hi) = (lo.max(20.0), hi.max(lo * 1.1));
    let mid = (lo * hi).sqrt();
    (0..n).map(|k| {
        let t = if n == 1 { 0.5 } else { k as f32 / (n - 1) as f32 };
        let f = lo * (hi / lo).powf(t);
        let f = mid * (f / mid).powf(stretch);
        (f * 2f32.powf(shift)).clamp(20.0, rate * 0.45)
    }).collect()
}

// ---------------------------------------------------------------------------------------------
// Filterbank

/// A Filterbank band level's id: Logic's float (Bank A 20 + k, Bank B 45 + k).
pub const fn fb_band(bank: usize, k: usize) -> u32 {
    (if bank == 0 { 20 } else { 45 }) + k as u32
}

static FB_P: std::sync::LazyLock<Vec<Param>> = std::sync::LazyLock::new(|| {
    let mut v = vec![
        Param::new(3, "Low Frequency", 20.0, 2000.0, 100.0, Unit::Hz),
        Param::new(4, "High Frequency", 1000.0, 20000.0, 8000.0, Unit::Hz),
        Param::new(5, "Formant Shift", -3.0, 3.0, 0.0, Unit::Octaves),
        Param::new(2, "Bands", 5.0, 20.0, 20.0, Unit::None),
        Param::menu(110, "Lowest", &["BP", "HP"], 0.0),
        Param::menu(111, "Highest", &["BP", "LP"], 0.0),
        Param::new(B + 6, "Resonance", 0.0, 100.0, 50.0, Unit::Percent),
        Param::new(B + 7, "Boost A", -24.0, 24.0, 0.0, Unit::Db),
        Param::new(B + 8, "Boost B", -24.0, 24.0, 0.0, Unit::Db),
        Param::menu(40, "Slope", &["1", "2"], 0.0),
        Param::new(65, "Fade A/B", 0.0, 100.0, 0.0, Unit::Percent),
        Param::new(B + 11, "Shift LFO Intensity", 0.0, 3.0, 0.0, Unit::Octaves),
        Param::new(B + 12, "Shift LFO Rate", -26.0, 20.0, 0.5, Unit::None),
        Param::menu(B + 13, "Shift LFO Wave", WAVES, 0.0),
        Param::new(B + 14, "Fade LFO Intensity", 0.0, 100.0, 0.0, Unit::Percent),
        Param::new(B + 15, "Fade LFO Rate", -26.0, 20.0, 0.5, Unit::None),
        Param::menu(B + 16, "Fade LFO Wave", WAVES, 0.0),
        Param::new(109, "Overdrive", 0.0, 1.0, 0.0, Unit::OnOff),
        Param::new(19, "Level", -36.0, 24.0, 0.0, Unit::Db),
        Param::new(B + 19, "Stereo Width", 0.0, 100.0, 50.0, Unit::Percent),
        Param::menu(B + 20, "Stereo Mode", STEREO_MODES, 0.0),
    ];
    for bank in 0..2 {
        for k in 0..MAXB {
            // (Logic's floats: Bank A's levels 20-39, Bank B's 45-64, in %)
            v.push(Param::new(fb_band(bank as usize, k), crate::kit::leak(format!("Bank {} Band {}", ["A", "B"][bank as usize], k + 1)), 0.0, 100.0, 100.0, Unit::Percent));
        }
    }
    v
});

pub struct Filterbank {
    p: Values,
    rate: f32,
    f: [[[Svf; 2]; MAXB]; 2],
    cs: Vec<f32>,
    q: f32,
    lfo: [Phase; 2],
    hold: [(f32, f32, f32); 2],
    bpm: f64,
    noise: Noise,
    n: u32,
}

impl Filterbank {
    pub fn new(rate: f32) -> Filterbank {
        let mut f = Filterbank { p: Values::new(FB_P.as_slice()), rate, f: [[[Svf::default(); 2]; MAXB]; 2], cs: Vec::new(), q: 1.0, lfo: [Phase::default(); 2], hold: [(0.0, 0.0, 0.0); 2], bpm: 120.0, noise: Noise(4242), n: 0 };
        f.update();
        f
    }
    fn tune(&mut self, shift_extra: f32) {
        let n = self.p.get(2).round() as usize;
        self.cs = centres(n, self.p.get(3), self.p.get(4), self.p.get(5) + shift_extra, 1.0, self.rate);
        let q = 1.0 + 20.0 * (self.p.get(B + 6) / 100.0).powi(2) + n as f32 * 0.3;
        self.q = q;
        for (k, c) in self.cs.iter().enumerate() {
            for s in 0..2 {
                for st in 0..2 {
                    self.f[s][k][st].set(self.rate, *c, q);
                }
            }
        }
    }
    fn update(&mut self) {
        self.tune(0.0);
    }
    fn clear(&mut self) {
        for x in self.f.iter_mut().flatten().flatten() {
            x.clear();
        }
    }
    fn tail_secs(&self) -> f32 {
        0.05
    }
}

impl Effect for Filterbank {
    fn set_tempo(&mut self, bpm: f64) {
        self.bpm = bpm.max(1.0);
    }
    fn process(&mut self, left: &mut [f32], right: &mut [f32]) {
        let nb = self.cs.len();
        let lvl = db(self.p.get(19));
        let (ba, bb) = (db(self.p.get(B + 7)), db(self.p.get(B + 8)));
        let steep = self.p.idx(40) == 1;
        let width = self.p.get(B + 19) / 100.0;
        let od = self.p.on(109);
        let ms = self.p.idx(B + 20) == 1;
        let (lowhp, highlp) = (self.p.idx(110) == 1, self.p.idx(111) == 1);
        let ga: Vec<f32> = (0..nb).map(|k| self.p.get(fb_band(0, k)) / 100.0).collect();
        let gb: Vec<f32> = (0..nb).map(|k| self.p.get(fb_band(1, k)) / 100.0).collect();
        for i in 0..left.len().min(right.len()) {
            // the LFOs: formant shift (re-tuned every 64 samples) and the A/B fade
            let ps = self.lfo[0].step(self.rate, lfo_hz(self.p.get(B + 12), self.bpm));
            let pf = self.lfo[1].step(self.rate, lfo_hz(self.p.get(B + 15), self.bpm));
            self.n += 1;
            let si = self.p.get(B + 11);
            if si > 0.0 && self.n % 64 == 0 {
                let m = lfo_wave(self.p.idx(B + 13), ps, &mut self.hold[0], &mut self.noise);
                self.tune(si * m);
            }
            let fm = lfo_wave(self.p.idx(B + 16), pf, &mut self.hold[1], &mut self.noise) * self.p.get(B + 14) / 100.0;
            let fade = (self.p.get(65) / 100.0 + 0.5 * fm).clamp(0.0, 1.0);
            let mono = 0.5 * (left[i] + right[i]);
            for (s, x) in [&mut left[i], &mut right[i]].into_iter().enumerate() {
                let inp = if ms { mono } else { *x };
                let mut y = 0.0;
                for k in 0..nb {
                    let o = self.f[s][k][0].run(inp);
                    let mut band = if k == 0 && lowhp { o.high } else if k == nb - 1 && highlp { o.low } else { o.band };
                    if steep {
                        let o2 = self.f[s][k][1].run(band);
                        band = if k == 0 && lowhp { o2.high } else if k == nb - 1 && highlp { o2.low } else { o2.band };
                    }
                    // each band normalised to unity at its centre
                    band /= if steep { self.q * self.q } else { self.q };
                    let g = ga[k] * ba * (1.0 - fade) + gb[k] * bb * fade;
                    // Stereo Width: 0 centres every band, the middle spreads them left to
                    // right in ascending order, Full alternates them
                    let (gl, gr) = band_lr(k, nb, width);
                    let side = if s == 0 { gl } else { gr };
                    y += band * g * side;
                }
                if od {
                    y = (y * 2.0).tanh();
                }
                *x = y * lvl;
            }
        }
    }
}

plugin_impl!(Filterbank);

// ---------------------------------------------------------------------------------------------
// TrackOscillator (vocoder)

const SCALES: &[(&str, [bool; 12])] = &[
    ("Chromatic", [true; 12]),
    ("Major", [true, false, true, false, true, true, false, true, false, true, false, true]),
    ("Minor", [true, false, true, true, false, true, false, true, true, false, true, false]),
    ("Major Chord", [true, false, false, false, true, false, false, true, false, false, false, false]),
    ("Minor Chord", [true, false, false, true, false, false, false, true, false, false, false, false]),
    // set by clicking keys of the small keyboard (USER_NOTES, absolute pitch classes); choosing it
    // again brings back the last edited scale
    ("user", [true, false, true, false, true, true, false, true, false, true, false, true]),
];
/// The index of "user" in the Scale menu.
pub const USER_SCALE: usize = 5;
/// The user scale's 12 notes (1 = in the scale), by pitch class.
pub const USER_NOTES: u32 = 69;

/// The notes (pitch classes) the oscillator is quantised to for a root and a scale; "user"
/// ignores the root.
pub fn scale_notes(root: usize, scale: usize, user: &[bool; 12]) -> [bool; 12] {
    if scale == USER_SCALE {
        return *user;
    }
    let sc = SCALES[scale.min(SCALES.len() - 1)].1;
    std::array::from_fn(|pc| sc[(pc + 12 - root) % 12])
}

static TO_P: std::sync::LazyLock<Vec<Param>> = std::sync::LazyLock::new(|| {
    let scales: &'static [&'static str] = Box::leak(SCALES.iter().map(|s| s.0).collect::<Vec<_>>().into_boxed_slice());
    let mut v = vec![
        Param::new(B, "Attack", 1.0, 200.0, 5.0, Unit::Ms),
        Param::new(10, "Release", 5.0, 2000.0, 80.0, Unit::Ms),
        Param::new(8, "Freeze", 0.0, 1.0, 0.0, Unit::OnOff),
        Param::new(2, "Bands", 5.0, 20.0, 20.0, Unit::None),
        Param::menu(B + 4, "Analysis In", &["Track", "SideChain"], 0.0),
        Param::new(13, "U/V Sensitivity", 0.0, 100.0, 50.0, Unit::Percent),
        Param::menu(B + 6, "U/V Mode", &["Noise", "N + Syn", "Blend"], 0.0),
        Param::new(14, "U/V Level", 0.0, 100.0, 30.0, Unit::Percent),
        Param::menu(B + 8, "Synthesis In", &["Track", "SideChain", "Osc."], 2.0),
        Param::new(16, "FM Ratio", 0.5, 8.0, 1.0, Unit::None),
        Param::new(B + 10, "FM Int", 0.0, 100.0, 30.0, Unit::Percent),
        Param::new(15, "Coarse Tune", -36.0, 36.0, 0.0, Unit::Semitones),
        Param::new(B + 12, "Fine Tune", -20.0, 20.0, 0.0, Unit::Hz),
        Param::new(B + 13, "Pitch Quantize Strength", 0.0, 100.0, 0.0, Unit::Percent),
        Param::new(B + 14, "Pitch Quantize Glide", 0.0, 1000.0, 20.0, Unit::Ms),
        Param::menu(B + 15, "Root", &["C", "C♯", "D", "D♯", "E", "F", "F♯", "G", "G♯", "A", "A♯", "B"], 0.0),
        Param::menu(B + 16, "Scale", scales, 0.0),
        Param::new(66, "Max Track", 100.0, 2000.0, 1000.0, Unit::Hz),
        Param::new(3, "Low Frequency", 20.0, 2000.0, 100.0, Unit::Hz),
        Param::new(4, "High Frequency", 1000.0, 20000.0, 8000.0, Unit::Hz),
        Param::menu(B + 20, "Lowest", &["BP", "HP"], 0.0),
        Param::menu(111, "Highest", &["BP", "LP"], 0.0),
        Param::new(6, "Formant Stretch", 0.5, 2.0, 1.0, Unit::Ratio),
        Param::new(5, "Formant Shift", -3.0, 3.0, 0.0, Unit::Octaves),
        Param::new(B + 24, "Resonance", 0.0, 100.0, 50.0, Unit::Percent),
        Param::new(43, "LFO Shift Intensity", 0.0, 3.0, 0.0, Unit::Octaves),
        Param::new(B + 26, "LFO Pitch Intensity", 0.0, 12.0, 0.0, Unit::Semitones),
        Param::menu(B + 27, "LFO Wave", WAVES, 0.0),
        Param::new(41, "LFO Rate", -26.0, 20.0, 5.0, Unit::None),
        Param::menu(B + 29, "Signal", &["Voc", "Syn", "Ana"], 0.0),
        Param::new(19, "Level", -36.0, 24.0, 0.0, Unit::Db),
        Param::new(B + 31, "Stereo Width", 0.0, 100.0, 50.0, Unit::Percent),
        // extended parameters (ids appended after the originals)
        Param::menu(B + 32, "Stereo Mode", STEREO_MODES, 1.0),
        Param::new(B + 33, "Synthesis Bands", 5.0, 20.0, 20.0, Unit::None),
        Param::menu(B + 34, "Track Mode", TRACK_MODES, 2.0),
        Param::new(B + 35, "Oscillator Wave", 0.0, 100.0, 0.0, Unit::None),
        Param::new(B + 36, "Fixed Note", 0.0, 127.0, 0.0, Unit::None),
    ];
    for k in 0..12u32 {
        v.push(Param::new(USER_NOTES + k, crate::kit::leak(format!("User Scale Note {k}")), 0.0, 1.0, SCALES[1].1[k as usize] as u8 as f32, Unit::OnOff).hide());
    }
    v
});

pub struct TrackOscillator {
    p: Values,
    rate: f32,
    // one analysis / synthesis bank per channel (s/s uses both, m/s only the first)
    ana: [[[Svf; 2]; MAXB]; 2],
    syn: [[[Svf; 2]; MAXB]; 2],
    env: [[Follower; MAXB]; 2],
    frozen: [[f32; MAXB]; 2],
    /// Analysis and synthesis band counts (the Bands and Synthesis Bands fields).
    na: usize,
    ns: usize,
    q: f32,
    qa: f32,
    // the tracking oscillator
    buf: Vec<f32>,
    at: usize,
    hop: usize,
    count: usize,
    pub hz: Option<f32>,
    pitch: Smooth,
    car: f32,
    noise: Noise,
    hp: Svf,
    lfo: Phase,
    hold: (f32, f32, f32),
    bpm: f64,
    voiced: f32,
    /// The Digiwave of oscillator 2 (rebuilt when Oscillator Wave changes).
    tab: Vec<f32>,
    tab_idx: usize,
    fft_cep: Fft,
    fft_hps: Fft,
    /// The side chain's block (Analysis In / Synthesis In: SideChain).
    side: Option<(Vec<f32>, Vec<f32>)>,
}

/// PolyBLEP residual of a unit-phase sawtooth step at phase 0 (dt = phase increment).
fn blep(p: f32, dt: f32) -> f32 {
    if p < dt {
        let t = p / dt;
        2.0 * t - t * t - 1.0
    } else if p > 1.0 - dt {
        let t = (p - 1.0) / dt;
        t * t + 2.0 * t + 1.0
    } else {
        0.0
    }
}

fn saw(p: f32, dt: f32) -> f32 {
    2.0 * p - 1.0 - blep(p, dt)
}

/// The tracking oscillator's FM generator. At `m` = 0 (FM Int 0) it is off and a sawtooth
/// sounds. With FM Int up, the sawtooth is shaped by the ratio into a pulse of width 1/ratio:
/// ratio 1 stays a sawtooth, 2 gives a 50% square, 3 a 33% pulse.
fn fm_osc(phase: f32, dt: f32, ratio: f32, m: f32) -> f32 {
    let s = saw(phase, dt);
    let d = (1.0 / ratio.max(0.5)).fract();
    let c = m * (d.min(1.0 - d) * 20.0).min(1.0);
    if c <= 0.0 {
        return s;
    }
    let s2 = saw((phase + d).fract(), dt);
    let pulse = (s - s2) / (2.0 * d.max(1.0 - d));
    s + (pulse - s) * c
}

/// One of the 100 Digiwaves (`idx` 1..=100) as a one-cycle table of `n` samples, peak 1: ten
/// spectral families (saw, square, triangle, 1/h², emphasised evens, formant peak, flat,
/// 1/sqrt(h), phase-shifted alternating, scattered) in ten steps of harmonic count.
fn digiwave(idx: usize, n: usize) -> Vec<f32> {
    let idx = idx.clamp(1, 100);
    let (fam, step) = ((idx - 1) / 10, (idx - 1) % 10);
    let hmax = 3 + step * 3;
    let mut t = vec![0f32; n];
    for h in 1..=hmax {
        let hf = h as f32;
        let (amp, ph) = match fam {
            0 => (1.0 / hf, 0.0),
            1 => (if h % 2 == 1 { 1.0 / hf } else { 0.0 }, 0.0),
            2 => (if h % 2 == 1 { 1.0 / (hf * hf) * if h % 4 == 1 { 1.0 } else { -1.0 } } else { 0.0 }, 0.0),
            3 => (1.0 / (hf * hf), 0.0),
            4 => (if h % 2 == 0 { 1.0 / hf } else { 0.3 / hf }, 0.0),
            5 => ((-((hf - (2.0 + step as f32)) / 2.0).powi(2)).exp(), 0.0),
            6 => (1.0, 0.0),
            7 => (1.0 / hf.sqrt(), 0.0),
            8 => (1.0 / hf * if h % 2 == 0 { -1.0 } else { 1.0 }, hf * 0.5),
            _ => (1.0 / hf * (0.3 + ((h * 2654435761usize) >> 7 & 255) as f32 / 255.0), 0.0),
        };
        for (i, v) in t.iter_mut().enumerate() {
            *v += amp * (crate::util::TAU * (hf * i as f32 / n as f32) + ph).sin();
        }
    }
    let pk = t.iter().fold(0f32, |m, v| m.max(v.abs())).max(1e-6);
    t.iter_mut().for_each(|v| *v /= pk);
    t
}

/// Pitch by cepstrum: the quefrency peak of the log spectrum's inverse transform.
fn track_cepstrum(fft: &Fft, buf: &[f32], rate: f32, lo: f32, hi: f32) -> Option<f32> {
    const N: usize = 2048;
    let n = buf.len().min(N);
    let energy: f32 = buf.iter().map(|x| x * x).sum();
    if energy < 1e-6 * buf.len() as f32 {
        return None;
    }
    let mut x = vec![C { re: 0.0, im: 0.0 }; N];
    for i in 0..n {
        let w = 0.5 - 0.5 * (crate::util::TAU * i as f32 / n as f32).cos();
        x[i].re = buf[buf.len() - n + i] * w;
    }
    fft.run(&mut x, false);
    // a floor at -40 dB under the peak keeps the empty bins from dominating the log spectrum
    let top = x.iter().map(|c| (c.re * c.re + c.im * c.im).sqrt()).fold(0f32, f32::max);
    for c in x.iter_mut() {
        *c = C { re: ((c.re * c.re + c.im * c.im).sqrt() + 0.01 * top).max(1e-9).ln(), im: 0.0 };
    }
    fft.run(&mut x, true);
    let (qlo, qhi) = (((rate / hi) as usize).max(3), ((rate / lo) as usize).min(N / 2 - 2));
    if qhi <= qlo {
        return None;
    }
    let cep: Vec<f32> = x.iter().map(|c| c.re / N as f32).collect();
    let q = (qlo..qhi).max_by(|&a, &b| cep[a].partial_cmp(&cep[b]).unwrap())?;
    let mean = cep[qlo..qhi].iter().sum::<f32>() / (qhi - qlo) as f32;
    let var = cep[qlo..qhi].iter().map(|v| (v - mean).powi(2)).sum::<f32>() / (qhi - qlo) as f32;
    if cep[q] < mean + 4.0 * var.sqrt() {
        return None;
    }
    let (a, b, c) = (cep[q - 1], cep[q], cep[q + 1]);
    let den = a - 2.0 * b + c;
    let off = if den.abs() > 1e-9 { (0.5 * (a - c) / den).clamp(-0.5, 0.5) } else { 0.0 };
    Some(rate / (q as f32 + off))
}

/// Pitch by the old FFT method: the harmonic product spectrum of the zero-padded magnitude spectrum.
fn track_fft(fft: &Fft, buf: &[f32], rate: f32, lo: f32, hi: f32) -> Option<f32> {
    const N: usize = 4096;
    let n = buf.len().min(N);
    let energy: f32 = buf.iter().map(|x| x * x).sum();
    if energy < 1e-6 * buf.len() as f32 {
        return None;
    }
    let mut x = vec![C { re: 0.0, im: 0.0 }; N];
    for i in 0..n {
        let w = 0.5 - 0.5 * (crate::util::TAU * i as f32 / n as f32).cos();
        x[i].re = buf[buf.len() - n + i] * w;
    }
    fft.run(&mut x, false);
    let mag: Vec<f32> = x[..N / 2].iter().map(|c| (c.re * c.re + c.im * c.im).sqrt()).collect();
    let bin = rate / N as f32;
    let (klo, khi) = (((lo / bin) as usize).max(2), ((hi / bin) as usize).min(N / 6 - 1));
    if khi <= klo + 2 {
        return None;
    }
    let hps = |k: usize| (mag[k] * mag[2 * k] * mag[3 * k]).max(1e-30).ln();
    let h: Vec<f32> = (klo..khi).map(hps).collect();
    let (i, &best) = h.iter().enumerate().max_by(|a, b| a.1.partial_cmp(b.1).unwrap())?;
    let mean = h.iter().sum::<f32>() / h.len() as f32;
    if best < mean + 6.0 {
        return None;
    }
    let k = i + klo;
    let off = if i > 0 && i + 1 < h.len() {
        let (a, b, c) = (h[i - 1], h[i], h[i + 1]);
        let den = a - 2.0 * b + c;
        if den.abs() > 1e-9 { (0.5 * (a - c) / den).clamp(-0.5, 0.5) } else { 0.0 }
    } else {
        0.0
    };
    Some((k as f32 + off) * bin)
}

impl TrackOscillator {
    pub fn new(rate: f32) -> TrackOscillator {
        let mut t = TrackOscillator {
            p: Values::new(TO_P.as_slice()),
            rate,
            ana: [[[Svf::default(); 2]; MAXB]; 2],
            syn: [[[Svf::default(); 2]; MAXB]; 2],
            env: [[Follower::new(rate, 5.0, 80.0); MAXB]; 2],
            frozen: [[0.0; MAXB]; 2],
            na: 20,
            ns: 20,
            q: 1.0,
            qa: 1.0,
            buf: vec![0.0; 1536],
            at: 0,
            hop: (rate / 50.0) as usize,
            count: 0,
            hz: None,
            pitch: Smooth::new(rate, 20.0, 220.0),
            car: 0.0,
            noise: Noise(777),
            hp: Svf::new(rate, 4000.0, 0.7),
            lfo: Phase::default(),
            hold: (0.0, 0.0, 0.0),
            bpm: 120.0,
            voiced: 1.0,
            tab: Vec::new(),
            tab_idx: 0,
            fft_cep: Fft::new(2048),
            fft_hps: Fft::new(4096),
            side: None,
        };
        t.update();
        t
    }
    fn tune(&mut self, shift_extra: f32) {
        let (na, ns) = (self.p.get(2).round() as usize, self.p.get(B + 33).round() as usize);
        let ca = centres(na, self.p.get(3), self.p.get(4), 0.0, 1.0, self.rate);
        let cs = centres(ns, self.p.get(3), self.p.get(4), self.p.get(5) + shift_extra, self.p.get(6), self.rate);
        self.na = ca.len();
        self.ns = cs.len();
        self.qa = 2.0 + self.na as f32 * 0.3;
        self.q = 2.0 + 18.0 * (self.p.get(B + 24) / 100.0).powi(2) + self.ns as f32 * 0.3;
        for c in 0..2 {
            for k in 0..self.na {
                for st in 0..2 {
                    self.ana[c][k][st].set(self.rate, ca[k], self.qa);
                }
            }
            for k in 0..self.ns {
                for st in 0..2 {
                    self.syn[c][k][st].set(self.rate, cs[k], self.q);
                }
            }
        }
    }
    fn update(&mut self) {
        self.tune(0.0);
        for e in self.env.iter_mut().flatten() {
            e.set(self.rate, self.p.get(B), self.p.get(10));
        }
        self.pitch.set_time(self.rate, self.p.get(B + 14).max(0.5));
    }
    fn clear(&mut self) {
        for f in self.ana.iter_mut().chain(self.syn.iter_mut()).flatten().flatten() {
            f.clear();
        }
    }
    fn tail_secs(&self) -> f32 {
        0.2
    }
    /// The tracker chosen by Track Mode.
    fn track(&self, w: &[f32]) -> Option<f32> {
        let max = self.p.get(66);
        match self.p.idx(B + 34) {
            0 => track_fft(&self.fft_hps, w, self.rate, 50.0, max),
            1 => track_cepstrum(&self.fft_cep, w, self.rate, 50.0, max),
            _ => yin(w, self.rate, 50.0, max),
        }
    }
    /// The oscillator's pitch: the detected one, pulled to the scale by Strength.
    fn quantise(&self, hz: f32) -> f32 {
        let s = self.p.get(B + 13) / 100.0;
        if s <= 0.0 {
            return hz;
        }
        let note = 69.0 + 12.0 * (hz / 440.0).log2();
        let root = self.p.idx(B + 15);
        let user: [bool; 12] = std::array::from_fn(|pc| self.p.on(USER_NOTES + pc as u32));
        let sc = scale_notes(root, self.p.idx(B + 16), &user);
        let base = note.round() as i32;
        let best = (-6..=6).map(|d| base + d).filter(|n| sc[n.rem_euclid(12) as usize]).min_by(|a, b| (*a as f32 - note).abs().partial_cmp(&(*b as f32 - note).abs()).unwrap()).unwrap_or(base) as f32;
        440.0 * 2f32.powf((note + (best - note) * s - 69.0) / 12.0)
    }
}

impl Effect for TrackOscillator {
    fn side_chain(&mut self, left: &[f32], right: &[f32]) {
        self.side = Some((left.to_vec(), right.to_vec()));
    }
    fn has_side_chain(&self) -> bool {
        true
    }
    fn process(&mut self, left: &mut [f32], right: &mut [f32]) {
        let side = self.side.take();
        // Analysis In / Synthesis In: SideChain uses the side chain (with none chosen, the
        // track, as Logic does)
        let ana_side = self.p.idx(B + 4) == 1 && side.is_some();
        let syn_side = self.p.idx(B + 8) == 1 && side.is_some();
        let osc = self.p.idx(B + 8) == 2;
        let freeze = self.p.on(8);
        let uv_mode = self.p.idx(B + 6);
        let uv_level = self.p.get(14) / 100.0;
        // Sensitivity has no effect in Blend mode
        let sens = if uv_mode == 2 { 0.5 } else { self.p.get(13) / 100.0 };
        let (ratio, fmi) = (self.p.get(16), self.p.get(B + 10) / 100.0);
        let coarse = 2f32.powf(self.p.get(15) / 12.0);
        let fine = self.p.get(B + 12);
        let signal = self.p.idx(B + 29);
        let lvl = db(self.p.get(19));
        let width = self.p.get(B + 31) / 100.0;
        let (lowhp, highlp) = (self.p.idx(B + 20) == 1, self.p.idx(111) == 1);
        let lfo_pitch = self.p.get(B + 26);
        let lfo_shift = self.p.get(43);
        // s/s: a bank per channel; m/s: the stereo input summed to mono first
        let nch = if self.p.idx(B + 32) == 0 { 2 } else { 1 };
        let fixed = self.p.get(B + 36).round();
        let wave = self.p.get(B + 35).round() as usize;
        if wave != self.tab_idx {
            self.tab_idx = wave;
            self.tab = if wave > 0 { digiwave(wave, 2048) } else { Vec::new() };
        }
        let (na, ns) = (self.na, self.ns);
        for i in 0..left.len().min(right.len()) {
            let inp = [left[i], right[i]];
            let track = 0.5 * (inp[0] + inp[1]);
            let scs = side.as_ref().map(|(a, b)| [a.get(i).copied().unwrap_or(0.0), b.get(i).copied().unwrap_or(0.0)]).unwrap_or([0.0; 2]);
            let sc = 0.5 * (scs[0] + scs[1]);
            let xm = if ana_side { sc } else { track };
            // pitch tracking
            self.buf[self.at] = xm;
            self.at = (self.at + 1) % self.buf.len();
            self.count += 1;
            if self.count >= self.hop {
                self.count = 0;
                let n = self.buf.len();
                let w: Vec<f32> = (0..n).map(|k| self.buf[(self.at + k) % n]).collect();
                self.hz = self.track(&w);
                if fixed >= 1.0 {
                    // Fixed Note: the oscillator sits on a note instead of tracking
                    self.pitch.target = 440.0 * 2f32.powf((fixed - 69.0) / 12.0);
                } else if let Some(f) = self.hz {
                    self.pitch.target = self.quantise(f);
                }
                if lfo_shift > 0.0 {
                    let m = lfo_wave(self.p.idx(B + 27), self.lfo.p, &mut self.hold, &mut self.noise);
                    self.tune(lfo_shift * m);
                }
            }
            let lp = self.lfo.step(self.rate, lfo_hz(self.p.get(41), self.bpm));
            let vib = if lfo_pitch > 0.0 { 2f32.powf(lfo_pitch * sine01(lp) / 12.0) } else { 1.0 };
            let f = (self.pitch.next() * coarse + fine) * vib;
            // oscillator 1: the FM generator (a sawtooth at FM Int 0); oscillator 2: a Digiwave
            let dt = (f / self.rate).clamp(1e-5, 0.45);
            self.car = (self.car + dt).fract();
            let o1 = fm_osc(self.car, dt, ratio, fmi);
            let oscv = if self.tab.is_empty() {
                o1 * 0.5
            } else {
                let tn = self.tab.len();
                let pos = self.car * tn as f32;
                let (i0, fr) = (pos as usize % tn, pos.fract());
                let o2 = self.tab[i0] * (1.0 - fr) + self.tab[(i0 + 1) % tn] * fr;
                (o1 + o2) * 0.35
            };
            // U/V: unvoiced (no pitch) parts replaced by noise / the high-passed input
            let hi = self.hp.run(xm).high;
            let unvoiced = self.hz.is_none() && xm.abs() > 0.002 * (1.0 - sens);
            self.voiced += 0.01 * ((if unvoiced { 0.0 } else { 1.0 }) - self.voiced);
            let uv = match uv_mode {
                0 => self.noise.next() * 0.3,
                1 => self.noise.next() * 0.2 + oscv * 0.5,
                _ => hi,
            } * uv_level * (1.0 - self.voiced);
            let mut out = [0f32; 2];
            let mut carriers = [0f32; 2];
            let mut xs = [0f32; 2];
            for c in 0..nch {
                let pick = |v: [f32; 2], mono: f32| if nch == 2 { v[c] } else { mono };
                let x = if ana_side { pick(scs, sc) } else { pick(inp, track) };
                let carrier = if osc { oscv } else if syn_side { pick(scs, sc) } else { pick(inp, track) };
                carriers[c] = carrier;
                xs[c] = x;
                let mut e = [0f32; MAXB];
                for k in 0..na {
                    let a = self.ana[c][k][0].run(x);
                    let a = self.ana[c][k][1].run(a.band).band / (self.qa * self.qa);
                    let v = if freeze { self.frozen[c][k] } else { self.env[c][k].run(a.abs()) };
                    self.frozen[c][k] = v;
                    e[k] = v;
                }
                for k in 0..ns {
                    // the synthesis band reads the analysis envelope at its relative position
                    let t = if ns > 1 { k as f32 / (ns - 1) as f32 * (na - 1) as f32 } else { 0.0 };
                    let (j, fr) = (t as usize, t.fract());
                    let env = e[j] * (1.0 - fr) + e[(j + 1).min(na - 1)] * fr;
                    let mut band = self.syn[c][k][0].run(carrier);
                    band = self.syn[c][k][1].run(if k == 0 && lowhp { band.high } else if k == ns - 1 && highlp { band.low } else { band.band });
                    let b = if k == 0 && lowhp { band.high } else if k == ns - 1 && highlp { band.low } else { band.band };
                    let y = b / (self.q * self.q) * env * 120.0;
                    let (gl, gr) = band_lr(k, ns, width);
                    if nch == 2 {
                        out[c] += y * if c == 0 { gl } else { gr };
                    } else {
                        out[0] += y * gl;
                        out[1] += y * gr;
                    }
                }
            }
            if nch == 1 {
                carriers[1] = carriers[0];
                xs[1] = xs[0];
            }
            let (l, r) = match signal {
                1 => (carriers[0], carriers[1]),
                2 => (xs[0], xs[1]),
                _ => (out[0] + uv, out[1] + uv),
            };
            left[i] = l * lvl;
            right[i] = r * lvl;
        }
    }
    fn readouts(&self) -> Vec<(&'static str, f32)> {
        self.hz.map(|f| vec![("Tracked Pitch", f)]).unwrap_or_default()
    }
    fn set_tempo(&mut self, bpm: f64) {
        self.bpm = bpm.max(1.0);
    }
}

plugin_impl!(TrackOscillator);

pub fn by_name(name: &str, rate: f32) -> Option<Box<dyn Effect>> {
    Some(match name {
        "EVOC 20 Filterbank" => Box::new(Filterbank::new(rate)),
        "EVOC 20 TrackOscillator" => Box::new(TrackOscillator::new(rate)),
        _ => return None,
    })
}

pub const NAMES: &[&str] = &["EVOC 20 Filterbank", "EVOC 20 TrackOscillator"];

#[cfg(test)]
mod tests {
    use super::*;
    use lg_dsp::Plugin;

    #[test]
    fn filterbank_band_fader_cuts_its_band() {
        let mut f = Filterbank::new(48000.0);
        f.set(2, 10.0);
        f.set(40, 1.0); // the steeper slope
        let x: Vec<f32> = (0..48000).map(|i| (crate::util::TAU * 1000.0 * i as f32 / 48000.0).sin() * 0.3).collect();
        let run = |f: &mut Filterbank| {
            let mut l = x.clone();
            let mut r = x.clone();
            f.reset();
            f.process(&mut l, &mut r);
            l[24000..].iter().fold(0.0f32, |m, v| m.max(v.abs()))
        };
        let a = run(&mut f);
        // the band nearest 1 kHz to zero
        let k = f.cs.iter().enumerate().min_by(|a, b| (a.1 - 1000.0).abs().partial_cmp(&(b.1 - 1000.0).abs()).unwrap()).unwrap().0;
        f.set(fb_band(0, k), 0.0);
        let b = run(&mut f);
        assert!(b < a * 0.6, "{a} {b}");
    }

    #[test]
    fn vocoder_follows_the_input_and_tracks_pitch() {
        let mut t = TrackOscillator::new(48000.0);
        let x: Vec<f32> = (0..48000).map(|i| {
            let s = i as f32 / 48000.0;
            0.3 * (crate::util::TAU * 200.0 * s).sin() + 0.15 * (crate::util::TAU * 400.0 * s).sin()
        }).collect();
        let mut l = x.clone();
        let mut r = x.clone();
        t.process(&mut l, &mut r);
        assert!((t.hz.unwrap() - 200.0).abs() < 3.0);
        assert!(l[24000..].iter().fold(0.0f32, |m, v| m.max(v.abs())) > 0.01);
        // silence in, silence out
        let mut l = vec![0.0; 9600];
        let mut r = l.clone();
        t.reset();
        let mut t2 = TrackOscillator::new(48000.0);
        t2.process(&mut l, &mut r);
        assert!(l.iter().all(|v| v.abs() < 1e-3));
    }

    #[test]
    fn user_scale_is_absolute_and_remembered() {
        // a scale at a root, then the user scale from clicked keys
        let c_major = scale_notes(0, 1, &[false; 12]);
        assert!(c_major[0] && c_major[4] && !c_major[1]);
        assert!(scale_notes(2, 1, &[false; 12])[6]);
        let mut user = c_major;
        user[1] = true;
        let got = scale_notes(7, USER_SCALE, &user);
        assert_eq!(got, user);
        // the oscillator quantises to it: 277 Hz (C#4) stays when C# is a user note
        let mut t = TrackOscillator::new(48000.0);
        t.set(B + 13, 100.0);
        t.set(B + 16, USER_SCALE as f32);
        for k in 0..12 {
            t.set(USER_NOTES + k as u32, if k == 9 { 1.0 } else { 0.0 });
        }
        let q = t.quantise(277.18);
        assert!((q - 440.0 * 2f32.powf(-1.0)).abs() < 0.5 || (q - 220.0).abs() < 0.5, "{q}");
    }

    #[test]
    fn lfo_waves_include_unipolar_square_and_smooth_random() {
        assert_eq!(WAVES[4], "Square (Unipolar)");
        let mut h = (0.0, 0.0, 0.0);
        let mut n = Noise(7);
        assert_eq!(lfo_wave(4, 0.25, &mut h, &mut n), 1.0);
        assert_eq!(lfo_wave(4, 0.75, &mut h, &mut n), 0.0);
        // smooth random moves continuously within a cycle; S&H holds a step
        let mut h = (0.0, 0.0, 0.0);
        let mut prev = lfo_wave(6, 0.0, &mut h, &mut n);
        for c in 0..4 {
            for i in 1..=100 {
                let p = i as f32 / 101.0;
                let v = lfo_wave(6, if c > 0 && i == 1 { 0.0 } else { p }, &mut h, &mut n);
                assert!((v - prev).abs() < 0.2, "jump {prev} -> {v}");
                prev = v;
            }
        }
        let mut h = (0.0, 0.0, 0.0);
        let a = lfo_wave(5, 0.1, &mut h, &mut n);
        assert_eq!(lfo_wave(5, 0.9, &mut h, &mut n), a);
    }

    #[test]
    fn stereo_width_centres_ascends_then_alternates() {
        for k in 0..5 {
            assert_eq!(band_lr(k, 5, 0.0), (1.0, 1.0));
        }
        // middle: lowest band left, highest right, in order
        let pans: Vec<f32> = (0..5).map(|k| { let (l, r) = band_lr(k, 5, 0.5); r - l }).collect();
        assert!(pans.windows(2).all(|w| w[1] > w[0]), "{pans:?}");
        assert_eq!(band_lr(0, 5, 0.5), (1.0, 0.0));
        // full: alternating
        assert_eq!(band_lr(2, 5, 1.0), (1.0, 0.0));
        assert_eq!(band_lr(3, 5, 1.0), (0.0, 1.0));
    }

    fn harm(f0: f32, n: usize) -> Vec<f32> {
        (0..n).map(|i| (1..=6).map(|h| (crate::util::TAU * f0 * h as f32 * i as f32 / 48000.0).sin() / h as f32).sum::<f32>() * 0.2).collect()
    }

    #[test]
    fn stereo_mode_ss_keeps_channels_apart_and_ms_sums() {
        assert_eq!(STEREO_MODES, &["s/s", "m/s"]);
        for tracker in [false, true] {
            let go = |mode: f32| {
                let x = harm(300.0, 24000);
                let (mut l, mut r) = (x.clone(), vec![0.0; x.len()]);
                if tracker {
                    let mut t = TrackOscillator::new(48000.0);
                    t.set(B + 32, mode);
                    t.set(B + 29, 2.0); // Ana: the analysis signal itself
                    t.process(&mut l, &mut r);
                } else {
                    let mut f = Filterbank::new(48000.0);
                    f.set(B + 20, mode);
                    f.process(&mut l, &mut r);
                }
                r[12000..].iter().fold(0.0f32, |m, v| m.max(v.abs()))
            };
            // s/s: a silent right channel stays silent; m/s: the left is summed into both
            assert!(go(0.0) < 1e-4 || tracker && go(0.0) < 1e-4, "ss");
            assert!(go(1.0) > 0.01, "ms");
        }
    }

    #[test]
    fn filterbank_stereo_width_spreads_bands_left_to_right() {
        let mut f = Filterbank::new(48000.0);
        f.set(2, 8.0);
        f.set(B + 19, 50.0);
        let mut n = Noise(99);
        let x: Vec<f32> = (0..24000).map(|_| n.next() * 0.2).collect();
        let (mut l, mut r) = (x.clone(), x.clone());
        f.process(&mut l, &mut r);
        // low bands lean left, high bands right: the left channel carries more low end
        let e = |v: &[f32]| v[12000..].iter().map(|a| a * a).sum::<f32>();
        let lo = |v: &[f32]| { let mut s = 0.0; let mut y = 0.0; for a in &v[12000..] { y += 0.05 * (a - y); s += y * y; } s };
        assert!(lo(&l) > lo(&r) * 1.2 && e(&l) > 0.0, "{} {}", lo(&l), lo(&r));
    }

    #[test]
    fn synthesis_bands_are_separate_from_analysis_bands() {
        let mut t = TrackOscillator::new(48000.0);
        t.set(2, 12.0);
        t.set(B + 33, 7.0);
        t.update();
        assert_eq!((t.na, t.ns), (12, 7));
        let mut l = harm(200.0, 24000);
        let mut r = l.clone();
        t.process(&mut l, &mut r);
        assert!(l[12000..].iter().fold(0.0f32, |m, v| m.max(v.abs())) > 0.001);
    }

    #[test]
    fn fm_ratio_shapes_saw_square_and_third_pulse() {
        let frac_high = |ratio: f32, m: f32| {
            let n = 4800;
            let mut hi = 0;
            let mut vals = Vec::new();
            for i in 0..n {
                let ph = i as f32 / n as f32;
                let v = fm_osc(ph, 1e-4, ratio, m);
                vals.push(v);
                if v > 0.0 {
                    hi += 1;
                }
            }
            (hi as f32 / n as f32, vals)
        };
        // FM Int 0: a sawtooth whatever the ratio; ratio 1: sawtooth too
        for (ratio, m) in [(2.0, 0.0), (1.0, 1.0)] {
            let (_, v) = frac_high(ratio, m);
            assert!(v[1000] < v[3000] && (v[2400] - (2.0 * 0.5 - 1.0)).abs() < 0.05, "{ratio} {m}");
        }
        let (sq, v) = frac_high(2.0, 1.0);
        assert!((sq - 0.5).abs() < 0.02 && (v[1000] - v[1200]).abs() < 0.05, "{sq}");
        let (p3, _) = frac_high(3.0, 1.0);
        assert!((p3 - 1.0 / 3.0).abs() < 0.02 || (p3 - 2.0 / 3.0).abs() < 0.02, "{p3}");
    }

    #[test]
    fn sensitivity_does_nothing_in_blend_mode() {
        let run = |sens: f32| {
            let mut t = TrackOscillator::new(48000.0);
            t.set(B + 6, 2.0);
            t.set(13, sens);
            t.set(14, 100.0);
            let mut l: Vec<f32> = (0..24000).map(|i| ((i * 7919 % 1000) as f32 / 500.0 - 1.0) * 0.1).collect();
            let mut r = l.clone();
            t.process(&mut l, &mut r);
            l
        };
        assert_eq!(run(0.0), run(100.0));
    }

    #[test]
    fn track_modes_find_the_pitch_and_fixed_note_pins_it() {
        let x = harm(200.0, 1536);
        for mode in 0..3 {
            let mut t = TrackOscillator::new(48000.0);
            t.set(B + 34, mode as f32);
            let hz = t.track(&x).unwrap_or(0.0);
            assert!((hz - 200.0).abs() < 8.0, "mode {mode}: {hz}");
        }
        // Fixed Note 69 pins the oscillator on A 440 while the input is 200 Hz
        let mut t = TrackOscillator::new(48000.0);
        t.set(B + 36, 69.0);
        t.set(B + 14, 0.0);
        let mut l = harm(200.0, 48000);
        let mut r = l.clone();
        t.process(&mut l, &mut r);
        assert!((t.pitch.target - 440.0).abs() < 0.1, "{}", t.pitch.target);
    }

    #[test]
    fn there_are_100_distinct_digiwaves() {
        let tabs: Vec<Vec<f32>> = (1..=100).map(|i| digiwave(i, 256)).collect();
        for (i, a) in tabs.iter().enumerate() {
            assert!((a.iter().fold(0f32, |m, v| m.max(v.abs())) - 1.0).abs() < 1e-3);
            for b in &tabs[i + 1..] {
                assert!(a.iter().zip(b).any(|(x, y)| (x - y).abs() > 1e-3), "duplicate wave {i}");
            }
        }
        let mut t = TrackOscillator::new(48000.0);
        t.set(B + 35, 37.0);
        let mut l = harm(200.0, 4800);
        let mut r = l.clone();
        t.process(&mut l, &mut r);
        assert_eq!(t.tab_idx, 37);
        assert_eq!(t.tab.len(), 2048);
    }
}
