//! The VA element's waveforms: the four classic ones (Sine, Square, Saw, Triangle, drawn by the
//! engine's band-limited oscillator) and Studio's own band-limited wavetable shapes, grouped in
//! the Wave menu's categories (Basic, Complex, Organ, Voice). Shapes are indices into NAMES; the
//! tables are built once from harmonic recipes (nothing sampled).

use crate::dsp::Osc;
use std::sync::OnceLock;

/// Every shape's name, in menu order (the first four are the engine's own oscillators).
pub const NAMES: &[&str] = &[
    "Sine", "Square", "Saw", "Triangle", "Pulse 25%", "Pulse 12%", "Half Sine", "Sine + Octave",
    "Soft Edge", "Hard Edge", "Hollow", "Buzz", "Bell", "Glass", "Reed", "Strings", "Brass", "Clav", "Growl", "Wire",
    "Organ 1", "Organ 2", "Organ Full", "Church", "Pipe", "Perc Organ",
    "Ah", "Ee", "Oh", "Oo", "Choir", "Nasal",
];

/// The Wave menu's categories: (name, first shape, one past the last).
pub const CATEGORIES: &[(&str, usize, usize)] = &[("Basic", 0, 8), ("Complex", 8, 20), ("Organ", 20, 26), ("Voice", 26, 32)];

const SIZE: usize = 1024;
const MIPS: usize = 8;
const TOP: usize = 256;

fn gauss(h: f32, c: f32, w: f32) -> f32 {
    (-((h - c) / w).powi(2)).exp()
}

fn pseudo(h: usize) -> f32 {
    let mut x = (h as u32).wrapping_mul(0x9E37_79B9) ^ 0x85EB_CA6B;
    x ^= x >> 15;
    x = x.wrapping_mul(0x2C1B_3C6D);
    x ^= x >> 13;
    (x & 0xFFFF) as f32 / 65535.0
}

/// Harmonic `h` (1…): its (amplitude, phase in cycles) for a shape.
fn harmonic(w: usize, h: usize) -> (f32, f32) {
    let hf = h as f32;
    let odd = h % 2 == 1;
    let pulse = |d: f32| (2.0 / (std::f32::consts::PI * hf) * (std::f32::consts::PI * hf * d).sin(), 0.25);
    let pick = |list: &[(usize, f32)]| list.iter().find(|e| e.0 == h).map(|e| (e.1, 0.0)).unwrap_or((0.0, 0.0));
    match w {
        4 => pulse(0.25),
        5 => pulse(0.12),
        6 => match h {
            1 => (0.5, 0.0),
            _ if h % 2 == 0 => (-2.0 / (std::f32::consts::PI * (hf * hf - 1.0)), 0.25),
            _ => (0.0, 0.0),
        },
        7 => match h {
            1 => (1.0, 0.0),
            2 => (0.5, 0.0),
            _ => (0.0, 0.0),
        },
        8 => (hf.powf(-1.6), 0.0),
        9 => (hf.powf(-0.75), 0.0),
        10 => (if odd { hf.powf(-0.6) } else { 0.0 }, 0.0),
        11 => (if h <= 24 { 1.0 - hf / 30.0 } else { 0.0 }, 0.0),
        12 => pick(&[(1, 1.0), (3, 0.7), (5, 0.4), (6, 0.5), (8, 0.3), (10, 0.25), (13, 0.15), (17, 0.1)]),
        13 => pick(&[(1, 1.0), (5, 0.6), (7, 0.55), (11, 0.4), (13, 0.35), (17, 0.2), (19, 0.15)]),
        14 => (hf.recip() * if odd { 1.0 } else { 1.4 }, 0.0),
        15 => (hf.recip() * if h % 4 == 0 { 0.3 } else { 1.0 }, 0.0),
        16 => (gauss(hf, 3.0, 2.8) + 0.12 / hf, 0.0),
        17 => (hf.powf(-0.9), if odd { 0.0 } else { 0.5 }),
        18 => (hf.powf(-0.5) * (1.0 + (hf * 1.7).sin()) * 0.5 + if h == 1 { 0.5 } else { 0.0 }, 0.0),
        19 => (if odd || h % 4 == 0 { hf.powf(-0.5) } else { 0.0 }, 0.0),
        20 => pick(&[(1, 0.9), (2, 0.7), (3, 0.5), (4, 0.4), (6, 0.3), (8, 0.2)]),
        21 => pick(&[(1, 0.9), (2, 0.8), (4, 0.6), (8, 0.4)]),
        22 => pick(&[(1, 1.0), (2, 1.0), (3, 1.0), (4, 1.0), (5, 1.0), (6, 1.0), (8, 1.0)]),
        23 => (if matches!(h, 1..=6 | 8 | 10 | 12) { hf.recip() } else { 0.0 }, 0.0),
        24 => (if odd { hf.powf(-0.8) } else if h == 2 { 0.3 } else { 0.0 }, 0.0),
        25 => pick(&[(1, 0.8), (2, 0.4), (3, 0.9), (4, 0.2), (6, 0.5)]),
        26 => ((gauss(hf, 4.0, 1.8) * 3.0 + gauss(hf, 10.0, 3.0) * 1.5 + 0.2) / hf, 0.0),
        27 => ((gauss(hf, 1.5, 1.0) * 3.0 + gauss(hf, 12.0, 3.0) * 1.5 + 0.1) / hf, 0.0),
        28 => ((gauss(hf, 3.0, 1.4) * 3.0 + gauss(hf, 7.0, 2.0) + 0.1) / hf, 0.0),
        29 => ((gauss(hf, 2.0, 1.0) * 3.0 + 0.05) / hf, 0.0),
        30 => ((gauss(hf, 4.0, 1.8) * 3.0 + gauss(hf, 10.0, 3.0) * 1.5 + 0.2) / hf, pseudo(h)),
        31 => ((gauss(hf, 2.0, 1.0) * 2.0 + gauss(hf, 8.0, 2.0) * 2.0 + 0.1) / hf, 0.0),
        _ => (0.0, 0.0),
    }
}

fn tables() -> &'static Vec<Vec<f32>> {
    static T: OnceLock<Vec<Vec<f32>>> = OnceLock::new();
    T.get_or_init(|| {
        let mut out = Vec::new();
        for w in 0..NAMES.len() {
            let mut peak = 0.0f32;
            let mut all = vec![0.0f32; SIZE * MIPS];
            for m in 0..MIPS {
                let hmax = (TOP >> m).max(2);
                let tab = &mut all[m * SIZE..(m + 1) * SIZE];
                for h in 1..=hmax {
                    let (a, ph) = harmonic(w, h);
                    if a == 0.0 {
                        continue;
                    }
                    for (i, x) in tab.iter_mut().enumerate() {
                        let t = i as f32 / SIZE as f32;
                        *x += a * (std::f32::consts::TAU * (h as f32 * t + ph)).sin();
                    }
                }
                if m == 0 {
                    peak = tab.iter().fold(1e-6f32, |p, x| p.max(x.abs()));
                }
                for x in tab.iter_mut() {
                    *x /= peak;
                }
            }
            out.push(all);
        }
        out
    })
}

/// Builds the tables now (the instrument calls it when created, off the audio thread).
pub fn warm() {
    let _ = tables();
}

/// The phase after the Sym knob moves the cycle's midpoint (0.5: unchanged).
fn warp(ph: f32, sym: f32) -> f32 {
    let s = sym.clamp(0.02, 0.98);
    if ph < s { 0.5 * ph / s } else { 0.5 + 0.5 * (ph - s) / (1.0 - s) }
}

/// A table shape at `phase` (cycles), `inc` the oscillator's step: the mip with no harmonic over Nyquist.
pub fn read(shape: usize, phase: f32, inc: f32, sym: f32) -> f32 {
    read_mip(shape, phase, mip(inc), sym)
}

/// The mip `read` uses for the step `inc` (work it out once per block, not per sample).
pub fn mip(inc: f32) -> usize {
    (TOP as f32 * inc * 2.0).max(1.0).log2().floor().clamp(0.0, (MIPS - 1) as f32) as usize
}

/// `read` with the mip already chosen.
#[inline]
pub fn read_mip(shape: usize, phase: f32, m: usize, sym: f32) -> f32 {
    let t = tables();
    let Some(tab) = t.get(shape) else { return 0.0 };
    let m = m.min(MIPS - 1);
    let p = warp(crate::dsp::wrap1(phase), sym) * SIZE as f32;
    let i = (p as usize).min(SIZE - 1);
    let f = p - i as f32;
    let tab = &tab[m * SIZE..(m + 1) * SIZE];
    tab[i] + (tab[(i + 1) % SIZE] - tab[i]) * f
}

/// One sample of a table shape from an oscillator (advances its phase).
pub fn tick(o: &mut Osc, shape: usize, inc: f32, sym: f32) -> f32 {
    tick_mip(o, shape, inc, mip(inc), sym)
}

/// `tick` with the mip for `inc` already chosen (`mip(inc)`).
#[inline]
pub fn tick_mip(o: &mut Osc, shape: usize, inc: f32, m: usize, sym: f32) -> f32 {
    let x = read_mip(shape, o.phase, m, sym);
    o.advance(inc);
    x
}

/// One cycle of any shape in `n` points for the VA waveform display (-1…1), Sym applied.
pub fn cycle(shape: usize, sym: f32, n: usize) -> Vec<f32> {
    (0..n)
        .map(|i| {
            let t = i as f32 / n as f32;
            match shape {
                0 => (std::f32::consts::TAU * t).sin(),
                1 => if t < sym.clamp(0.02, 0.98) { 1.0 } else { -1.0 },
                2 => 2.0 * t - 1.0,
                3 => 4.0 * (t - 0.5).abs() - 1.0,
                _ => read(shape, t, 1.0 / n as f32 * 0.5, sym),
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn menu_matches_the_categories() {
        assert_eq!(NAMES.len(), 32);
        assert_eq!(CATEGORIES.last().unwrap().2, NAMES.len());
        assert!(NAMES.len() >= 24, "dozens of waves");
        let c = CATEGORIES.iter().find(|c| c.0 == "Complex").unwrap();
        assert_eq!(NAMES[c.1], "Soft Edge");
    }

    #[test]
    fn every_shape_has_a_fundamental_and_is_normalised() {
        for w in 0..NAMES.len() {
            assert!(harmonic(w, 1).0 > 0.0 || w < 4 || harmonic(w, 1).0 != 0.0, "{}", NAMES[w]);
            if w >= 4 {
                let c = cycle(w, 0.5, 256);
                let pk = c.iter().fold(0.0f32, |p, x| p.max(x.abs()));
                assert!(pk > 0.25 && pk <= 1.5, "{} peak {pk}", NAMES[w]);
            }
        }
    }

    #[test]
    fn sym_moves_the_cycle() {
        let a = cycle(8, 0.5, 64);
        let b = cycle(8, 0.25, 64);
        assert!(a.iter().zip(&b).any(|(x, y)| (x - y).abs() > 0.1));
    }
}
