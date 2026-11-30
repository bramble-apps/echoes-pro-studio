//! Alchemy's Analyzed formant section: an import with Formant on (Additive, Spectral or Add+Spec)
//! extracts the sound's resonances as a time-varying formant filter shape (a spectral envelope
//! every analysis frame) and flattens the resynthesised data by it; the voice puts the shape back
//! on its partials, with On, Shift (semitones), KTrack (0 %: the resonances stay where they were;
//! 100 %: they follow the played note), Size (stretches the resonances around Center: raising it
//! moves those below Center up and those above down; Center does nothing at 100 %) and Smooth
//! (how fast the filter follows the analysis: high values slow and smooth it, low values step
//! frame to frame and can chatter).

use lg_dsp::{Param, Unit};

use crate::alchemy_add::{AddData, Field};
use crate::alchemy_partials::id;
use crate::alchemy_spec::{self as sp, SpecData};

/// Bands of the formant shape: log-spaced from 40 Hz to 20 kHz.
pub const NB: usize = 72;
/// Per-source parameters, after the additive / spectral / synthesized-formant ones.
pub const FA_ON: u32 = 57;
pub const FA_SHIFT: u32 = 58;
pub const FA_KTRACK: u32 = 59;
pub const FA_SIZE: u32 = 60;
pub const FA_CENTER: u32 = 61;
pub const FA_SMOOTH: u32 = 62;

pub fn band_hz(i: f32) -> f32 {
    40.0 * 500f32.powf(i / (NB - 1) as f32)
}

fn band_of(hz: f32) -> f32 {
    ((hz.max(1.0) / 40.0).ln() / 500f32.ln() * (NB - 1) as f32).clamp(0.0, (NB - 1) as f32)
}

pub fn params() -> Vec<Param> {
    let leak = |s: String| -> &'static str { Box::leak(s.into_boxed_str()) };
    let mut v = Vec::new();
    for (s, l) in ["A", "B", "C", "D"].iter().enumerate() {
        v.push(Param::new(id(s, FA_ON), leak(format!("Analyzed Formant On {l}")), 0.0, 1.0, 0.0, Unit::OnOff));
        v.push(Param::new(id(s, FA_SHIFT), leak(format!("Analyzed Shift {l}")), -24.0, 24.0, 0.0, Unit::Semitones));
        v.push(Param::new(id(s, FA_KTRACK), leak(format!("Analyzed KTrack {l}")), 0.0, 100.0, 0.0, Unit::Percent));
        v.push(Param::new(id(s, FA_SIZE), leak(format!("Analyzed Size {l}")), 25.0, 400.0, 100.0, Unit::Percent));
        v.push(Param::new(id(s, FA_CENTER), leak(format!("Analyzed Center {l}")), 50.0, 10000.0, 1000.0, Unit::Hz));
        v.push(Param::new(id(s, FA_SMOOTH), leak(format!("Analyzed Smooth {l}")), 0.0, 1.0, 0.5, Unit::Ratio));
    }
    v
}

/// The analysed formant filter shape: a gain per band (peak 1) every `hop` seconds.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FormantData {
    pub hop: f32,
    pub frames: Vec<[f32; NB]>,
}

/// The section's settings for one source.
#[derive(Clone, Copy, Debug, Default)]
pub struct Analyzed {
    pub on: bool,
    pub shift: f32,
    pub ktrack: f32,
    pub size: f32,
    pub center: f32,
    pub smooth: f32,
}

impl Analyzed {
    pub fn read(p: &dyn Fn(u32) -> f32, s: usize) -> Analyzed {
        Analyzed {
            on: p(id(s, FA_ON)) >= 0.5,
            shift: p(id(s, FA_SHIFT)),
            ktrack: p(id(s, FA_KTRACK)) / 100.0,
            size: p(id(s, FA_SIZE)).max(1.0) / 100.0,
            center: p(id(s, FA_CENTER)).max(1.0),
            smooth: p(id(s, FA_SMOOTH)),
        }
    }
    /// Where on the analysed shape a partial at `hz` reads its gain, for a note `ratio` times the
    /// root's frequency.
    pub fn lookup_hz(&self, hz: f32, ratio: f32) -> f32 {
        let mut f = hz / 2f32.powf(self.shift / 12.0);
        f /= ratio.max(1e-3).powf(self.ktrack);
        // Size: the resonance at R sounds at Center·(R/Center)^(1/Size)
        if (self.size - 1.0).abs() > 1e-4 {
            f = self.center * (f.max(1.0) / self.center).powf(self.size);
        }
        f
    }
    /// The smoothing coefficient for a block of `dt` seconds.
    pub fn coef(&self, dt: f32) -> f32 {
        if self.smooth <= 0.0 {
            return 1.0;
        }
        let tau = 0.0005 + self.smooth * self.smooth * 0.6;
        1.0 - (-dt / tau).exp()
    }
}

/// A smooth spectral envelope through (band, amplitude) points: interpolated between them, then
/// lightly blurred across bands; peak 1.
fn envelope(points: &mut [(f32, f32)]) -> [f32; NB] {
    let mut e = [0.0f32; NB];
    points.sort_by(|a, b| a.0.total_cmp(&b.0));
    if points.is_empty() {
        return [1.0; NB];
    }
    for (i, x) in e.iter_mut().enumerate() {
        let b = i as f32;
        let j = points.partition_point(|p| p.0 < b);
        *x = if j == 0 {
            points[0].1
        } else if j >= points.len() {
            points[points.len() - 1].1 * 0.5
        } else {
            let (a, c) = (points[j - 1], points[j]);
            let f = if c.0 > a.0 { (b - a.0) / (c.0 - a.0) } else { 0.0 };
            a.1 + (c.1 - a.1) * f
        };
    }
    let mut s = e;
    for i in 0..NB {
        let l = e[i.saturating_sub(1)];
        let r = e[(i + 1).min(NB - 1)];
        s[i] = 0.25 * l + 0.5 * e[i] + 0.25 * r;
    }
    let pk = s.iter().cloned().fold(1e-9, f32::max);
    s.map(|x| (x / pk).max(1e-3))
}

impl FormantData {
    pub fn is_empty(&self) -> bool {
        self.frames.is_empty()
    }
    /// The shape's gain at `hz`, time `t`: the nearest frame (Smooth does the gliding).
    pub fn gain(&self, t: f32, hz: f32) -> f32 {
        let Some(fr) = self.frames.get(((t.max(0.0) / self.hop.max(1e-4)).round() as usize).min(self.frames.len().saturating_sub(1))) else { return 1.0 };
        let b = band_of(hz);
        let i = b.floor() as usize;
        let j = (i + 1).min(NB - 1);
        let f = b - i as f32;
        // above 20 kHz or below 40 Hz: the edge band
        fr[i] * (1.0 - f) + fr[j] * f
    }
    /// Formant analysis of additive data: a shape per snapshot from the partials' levels, and the
    /// partials flattened by it (the Analyzed section puts it back).
    pub fn from_add(d: &mut AddData) -> FormantData {
        let times = d.times();
        let hop = if times.len() > 1 { (times[times.len() - 1] - times[0]) / (times.len() - 1) as f32 } else { 0.02 };
        let mut frames = Vec::with_capacity(times.len());
        for &t in &times {
            let mut pts: Vec<(f32, f32)> = (0..d.count()).map(|k| (band_of(d.f0 * (k + 1) as f32), d.value(k, t, Field::Amp))).filter(|p| p.1 > 0.0).collect();
            frames.push(envelope(&mut pts));
        }
        let fd = FormantData { hop: hop.max(1e-3), frames };
        let f0 = d.f0;
        for (k, env) in d.partials.iter_mut().enumerate() {
            for p in env.iter_mut() {
                let g = fd.gain(p.t - times.first().copied().unwrap_or(0.0), f0 * (k + 1) as f32);
                p.amp = (p.amp / g).min(1.0);
            }
        }
        fd
    }
    /// Formant analysis of spectral data: a shape per column from the bins (blurred over a third
    /// of an octave), and the bins flattened by it.
    pub fn from_spec(d: &mut SpecData) -> FormantData {
        let mut frames = Vec::with_capacity(d.cols);
        for c in 0..d.cols {
            let mut pts: Vec<(f32, f32)> = Vec::with_capacity(NB);
            for i in 0..NB {
                let hz = band_hz(i as f32);
                let (lo, hi) = (sp::bin_of_hz(hz / 1.12).floor() as usize, sp::bin_of_hz(hz * 1.12).ceil() as usize);
                let n = (hi - lo + 1) as f32;
                let a: f32 = (lo..=hi).map(|b| sp::amp(d.cell(sp::Chan::Both, c, b))).sum::<f32>() / n;
                pts.push((i as f32, a));
            }
            frames.push(envelope(&mut pts));
        }
        let fd = FormantData { hop: sp::HOP, frames };
        for c in 0..d.cols {
            for b in 0..sp::BINS {
                let g = fd.gain(c as f32 * sp::HOP, sp::bin_hz(b));
                let i = c * sp::BINS + b;
                d.l[i] = sp::level((sp::amp(d.l[i]) / g).min(1.0));
                d.r[i] = sp::level((sp::amp(d.r[i]) / g).min(1.0));
            }
        }
        fd
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::alchemy_add::Pt;

    fn vowel() -> AddData {
        // 40 harmonics of 200 Hz under one resonance at 1 kHz
        let f0 = 200.0;
        let partials = (0..40)
            .map(|k| {
                let f = f0 * (k + 1) as f32;
                let a = (-((f / 1000.0).log2() * 2.0).powi(2)).exp();
                vec![Pt { t: 0.0, amp: a, tune: 0.0, pan: 0.0 }, Pt { t: 0.5, amp: a, tune: 0.0, pan: 0.0 }]
            })
            .collect();
        AddData { partials, phase: vec![0.0; 40], f0, root: 55, markers: Vec::new() }
    }

    #[test]
    fn analysis_flattens_and_restores() {
        let mut d = vowel();
        let before: Vec<f32> = (0..40).map(|k| d.value(k, 0.1, Field::Amp)).collect();
        let fd = FormantData::from_add(&mut d);
        let after: Vec<f32> = (0..40).map(|k| d.value(k, 0.1, Field::Amp)).collect();
        // flattened: the far partials are no longer much quieter
        assert!(after[30] > before[30] * 5.0);
        // put back at the same pitch: the resonance peak is near 1 kHz again
        let a = Analyzed { on: true, size: 1.0, center: 1000.0, ..Default::default() };
        let g: Vec<f32> = (0..40).map(|k| after[k] * fd.gain(0.1, a.lookup_hz(200.0 * (k + 1) as f32, 1.0))).collect();
        let pk = (0..40).max_by(|&i, &j| g[i].total_cmp(&g[j])).unwrap();
        assert_eq!(pk, 4, "{g:?}");
    }

    #[test]
    fn shift_ktrack_size() {
        let a = Analyzed { on: true, shift: 12.0, ktrack: 0.0, size: 1.0, center: 1000.0, smooth: 0.5 };
        assert!((a.lookup_hz(2000.0, 1.0) - 1000.0).abs() < 0.5, "an octave up reads an octave down");
        // KTrack 0: the resonances stay; 100 %: they follow the note
        let k0 = Analyzed { shift: 0.0, ..a };
        assert!((k0.lookup_hz(1000.0, 2.0) - 1000.0).abs() < 0.5);
        let k1 = Analyzed { ktrack: 1.0, ..k0 };
        assert!((k1.lookup_hz(2000.0, 2.0) - 1000.0).abs() < 0.5);
        // Size up: a resonance below Center sounds higher, above it lower; at 100 % Center does nothing
        let s2 = Analyzed { size: 2.0, ..k0 };
        let heard = |r: f32| s2.center * (r / s2.center).powf(1.0 / s2.size);
        assert!(heard(500.0) > 500.0 && heard(4000.0) < 4000.0);
        assert!((s2.lookup_hz(heard(500.0), 1.0) - 500.0).abs() < 1.0);
        let c = Analyzed { center: 300.0, ..k0 };
        assert_eq!(c.lookup_hz(700.0, 1.0), k0.lookup_hz(700.0, 1.0));
        // Smooth: high values glide slowly, 0 jumps
        assert_eq!(Analyzed { smooth: 0.0, ..k0 }.coef(0.001), 1.0);
        assert!(Analyzed { smooth: 1.0, ..k0 }.coef(0.001) < 0.01);
    }

    #[test]
    fn spectral_analysis_too() {
        let mut d = SpecData::blank(0.1);
        d.stamp(sp::Chan::Both, 5.0, sp::bin_of_hz(1000.0), &sp::Brush::shape(0, 6.0), sp::Op::Normal, 1.0);
        let fd = FormantData::from_spec(&mut d);
        assert_eq!(fd.frames.len(), d.cols);
        assert!(fd.gain(5.0 * sp::HOP, 1000.0) > fd.gain(5.0 * sp::HOP, 8000.0));
    }
}
