//! Chroma Saturator (working name): the stand-in for Logic's ChromaGlow, an analogue-colour
//! saturator with five models, two styles each.
//!
//! - Retro Tube: a triode stage — asymmetric, grid current softly compressing the positive side,
//!   rich 2nd harmonic, slightly rounded highs.
//! - Modern Tube: a cleaner, symmetric tube stage (mostly 3rd harmonic), extended highs.
//! - Nostalgia Magnetic Tape: tape — pre-emphasis before a soft symmetric (hysteresis-like)
//!   saturation and de-emphasis after, a head bump near 60 Hz and gentle top-end loss.
//! - Squeeze: a compressing saturator; the drive also pushes a fast level-dependent gain
//!   reduction (Style: soft or hard press).
//! - Warm Tape: a darker, thicker tape with more low-mid weight.
//! Drive sets how hard the model is pushed (0-100 %; the loudness is compensated), Saturation the
//! share of the coloured signal, Level In / Out the gains. The optional filter (a high cut) and
//! "Bypass Below" (keeps lows under its frequency out of the saturation) are as Logic's.
//! The model runs 4x oversampled.
//!
//! Parameter positions come from the sample projects' ChromaGlow blocks and Logic's string
//! order; only some are pinned (see the report): treat them as provisional.

use crate::distortion::Over4;
use crate::util::{Biquad, Coefs, Follower, OnePole, Values, db, flush, plugin_impl};
use lg_dsp::{Param, Unit};

/// Logic 13's models (11.0 called the third Nostalgia Magnetic Tape; its fifth was Warm Tape).
pub const MODELS: &[&str] = &["Retro Tube", "Modern Tube", "Magnetic", "Squeeze", "Analog Preamp"];
pub const SLOPES: &[&str] = &["12 dB/Oct", "24 dB/Oct", "36 dB/Oct", "48 dB/Oct"];
pub const PLACES: &[&str] = &["Pre", "Post"];

/// The Style choices of each model (Logic lists them per model).
pub const STYLES: [&[&str]; 5] = [&["Clean", "Colorful"], &["Clean", "Colorful"], &["Colorful", "Clean"], &["Soft Press", "Hard Press"], &["Clean", "Colorful"]];

/// The parameter id holding the Style of `model`.
pub fn style_param_id(model: usize) -> u32 {
    1008 + model.min(4) as u32
}

/// The curve's internal style (0 gentle, 1 pushed) for a model's menu index: Magnetic lists
/// Colorful (transformer on) first.
fn style_of(model: usize, idx: usize) -> usize {
    if model == 2 { 1 - idx.min(1) } else { idx.min(1) }
}

static PARAMS: [Param; 26] = [
    Param::menu(1, "Model", MODELS, 0.0),
    // (superseded by the per-model Style menus 1008-1012; kept so saved blocks still load)
    Param::menu(2, "Style", &["Style 1", "Style 2"], 0.0).hide(),
    Param::new(7, "Level In", -24.0, 24.0, 0.0, Unit::Db),
    Param::new(8, "Level Out", -24.0, 24.0, -1.0, Unit::Db),
    Param::new(10, "Drive", 0.0, 100.0, 35.0, Unit::Percent),
    Param::new(1014, "Saturation", 0.0, 100.0, 10.0, Unit::Percent),
    Param::new(12, "High Cut On", 0.0, 1.0, 0.0, Unit::OnOff),
    Param::new(15, "High Cut Frequency", 20.0, 20000.0, 20000.0, Unit::Hz),
    Param::new(16, "High Cut Resonance", 0.1, 10.0, 0.71, Unit::Ratio),
    // (our own ids) the High Cut's slope and place, and the Low Cut section
    Param::menu(1001, "High Cut Slope", SLOPES, 0.0),
    Param::menu(1002, "High Cut Pre/Post", PLACES, 1.0),
    Param::new(17, "Low Cut On", 0.0, 1.0, 0.0, Unit::OnOff),
    Param::new(20, "Low Cut Frequency", 20.0, 20000.0, 20.0, Unit::Hz),
    Param::new(21, "Low Cut Resonance", 0.1, 10.0, 0.71, Unit::Ratio),
    Param::menu(1006, "Low Cut Slope", SLOPES, 0.0),
    Param::menu(1007, "Low Cut Pre/Post", PLACES, 0.0),
    Param::new(22, "Bypass Below On", 0.0, 1.0, 0.0, Unit::OnOff),
    Param::new(23, "Bypass Below", 20.0, 2000.0, 500.0, Unit::Hz),
    Param::new(1015, "Bypass Below Q", 0.1, 10.0, 0.71, Unit::Ratio),
    Param::new(6, "Mix Mode", 0.0, 1.0, 1.0, Unit::OnOff),
    // (our own ids) a Style menu per model: Retro Tube / Modern Tube / Analog Preamp Clean and
    // Colorful, Magnetic Colorful (transformer on) and Clean (transformer off), Squeeze Soft
    // Press and Hard Press; only the current model's is used
    Param::menu(1008, "Retro Tube Style", STYLES[0], 0.0),
    Param::menu(1009, "Modern Tube Style", STYLES[1], 0.0),
    Param::menu(1010, "Magnetic Style", STYLES[2], 1.0),
    Param::menu(1011, "Squeeze Style", STYLES[3], 0.0),
    Param::menu(1012, "Analog Preamp Style", STYLES[4], 0.0),
    // (our own id) the effect's share against the dry signal
    Param::new(9, "Mix", 0.0, 100.0, 100.0, Unit::Percent),
];

pub struct ChromaGlow {
    p: Values,
    rate: f32,
    os: [Over4; 2],
    pre: [Biquad; 2],
    post: [Biquad; 2],
    bump: [Biquad; 2],
    tone: [OnePole; 2],
    filt: [Biquad; 2],
    /// High Cut / Low Cut: up to four 12 dB stages each, per side.
    hc: [[Biquad; 4]; 2],
    lc: [[Biquad; 4]; 2],
    split: [Biquad; 2],
    env: Follower,
    hyst: [f32; 2],
    dc: [f32; 2],
    dck: f32,
}

impl ChromaGlow {
    pub fn new(rate: f32) -> ChromaGlow {
        let mut c = ChromaGlow {
            p: Values::new(&PARAMS),
            rate,
            os: [Over4::new(rate); 2],
            pre: [Biquad::default(); 2],
            post: [Biquad::default(); 2],
            bump: [Biquad::default(); 2],
            tone: [OnePole::default(); 2],
            filt: [Biquad::default(); 2],
            hc: [[Biquad::default(); 4]; 2],
            lc: [[Biquad::default(); 4]; 2],
            split: [Biquad::default(); 2],
            env: Follower::new(rate, 2.0, 80.0),
            hyst: [0.0; 2],
            dc: [0.0; 2],
            dck: 1.0 - (-crate::util::TAU * 8.0 / rate).exp(),
        };
        c.update();
        c
    }

    fn update(&mut self) {
        let (r, p) = (self.rate, &self.p);
        let model = p.idx(1);
        let tape = model == 2;
        // Magnetic Clean = transformer off: no low-end transformer bump
        let transformer = style_of(2, p.idx(style_param_id(2))) == 1;
        // tape emphasis: lift the highs into the saturation, take them back after
        let (pre, post, bump, tone): (Coefs, Coefs, Coefs, f32) = if tape {
            let e = if model == 2 { 6.0 } else { 3.0 };
            (Coefs::high_shelf(r, 3000.0, 0.7, e), Coefs::high_shelf(r, 3000.0, 0.7, -e), if transformer { Coefs::peak(r, 62.0, 1.1, 2.0) } else { Coefs::THRU }, if model == 2 { 15000.0 } else { 9000.0 })
        } else {
            // Analog Preamp: a transformer's low-end weight and a soft top
            if model == 4 { (Coefs::THRU, Coefs::THRU, Coefs::peak(r, 110.0, 0.8, 1.8), 16000.0) } else { (Coefs::THRU, Coefs::THRU, Coefs::THRU, if model == 0 { 14000.0 } else { 20000.0 }) }
        };
        for s in 0..2 {
            self.pre[s].c = pre;
            self.post[s].c = post;
            self.bump[s].c = bump;
            self.tone[s].set(r, tone.min(r * 0.45));
            self.filt[s].c = Coefs::THRU;
            // the steeper the slope, the more stages; the resonance on the last one
            let (hn, ln) = (p.idx(1001).min(3) + 1, p.idx(1006).min(3) + 1);
            for k in 0..4 {
                let q = |n: usize, res: f32| if k + 1 == n { res } else { 0.707 };
                self.hc[s][k].c = if p.on(12) && k < hn { Coefs::lowpass(r, p.get(15).min(r * 0.45), q(hn, p.get(16))) } else { Coefs::THRU };
                self.lc[s][k].c = if p.on(17) && k < ln { Coefs::highpass(r, p.get(20).min(r * 0.45), q(ln, p.get(21))) } else { Coefs::THRU };
            }
            self.split[s].c = Coefs::lowpass(r, p.get(23), p.get(1015));
        }
    }

    fn clear(&mut self) {
        for s in 0..2 {
            for b in [&mut self.pre[s], &mut self.post[s], &mut self.bump[s], &mut self.filt[s], &mut self.split[s]] {
                b.clear();
            }
            for b in self.hc[s].iter_mut().chain(self.lc[s].iter_mut()) {
                b.clear();
            }
            self.os[s].clear();
            self.tone[s].y = 0.0;
        }
        self.hyst = [0.0; 2];
        self.dc = [0.0; 2];
        self.env.env = 0.0;
    }

    fn tail_secs(&self) -> f32 {
        0.05
    }
}

/// The models' transfer curves (input already driven).
#[inline]
fn curve(model: usize, style: usize, u: f32, hyst: &mut f32) -> f32 {
    match model {
        0 => {
            // triode: the positive side squashes earlier (grid current)
            let a = if style == 0 { 0.35 } else { 0.55 };
            if u >= 0.0 { (u * (1.0 + a)).tanh() / (1.0 + a) } else { u / (1.0 + (u * 0.7).powi(2)).sqrt() }
        }
        1 => {
            let k = if style == 0 { 1.0 } else { 1.6 };
            (u * k).tanh() / k + 0.03 * (u * k).tanh().powi(3)
        }
        4 => {
            // preamp: a gentle asymmetric curve (even harmonics), harder in Colorful
            let a = if style == 0 { 0.15 } else { 0.4 };
            let v = u + a * u * u * 0.25;
            v / (1.0 + v.abs().powf(2.5)).powf(0.4)
        }
        2 => {
            // tape: soft symmetric curve with a little lag (hysteresis-like memory)
            let v = u + 0.12 * (*hyst - u);
            *hyst = flush(v);
            let k = if style == 0 { 1.0 } else { 1.4 };
            (v * k).tanh() / k
        }
        _ => {
            let hard = style == 1;
            if hard { u.clamp(-1.2, 1.2) * 0.85 + 0.15 * u.tanh() } else { u / (1.0 + u.abs()) * 1.3 }
        }
    }
}

impl lg_dsp::Effect for ChromaGlow {
    fn process(&mut self, left: &mut [f32], right: &mut [f32]) {
        let p = &self.p;
        let model = p.idx(1).min(4);
        let style = style_of(model, p.idx(style_param_id(model)));
        let mix = p.get(9) / 100.0;
        let drive = db(p.get(10) / 100.0 * 24.0);
        let sat = (p.get(1014) / 100.0 * 0.85 + 0.15).min(1.0);
        let (lin, lout) = (db(p.get(7)), db(p.get(8)));
        let bypass_below = p.on(22);
        let (hc_pre, lc_pre) = (p.idx(1002) == 0, p.idx(1007) == 0);
        // loudness compensation for Drive (most of it)
        let comp = 1.0 / drive.powf(0.85);
        for i in 0..left.len().min(right.len()) {
            if model == 3 {
                let a = (left[i].abs().max(right[i].abs())) * lin * drive;
                self.env.run(a);
            }
            let squeeze = if model == 3 { 1.0 / (1.0 + 0.8 * self.env.env.max(0.0)) } else { 1.0 };
            for (s, x) in [&mut left[i], &mut right[i]].into_iter().enumerate() {
                let dry = *x;
                let mut input = *x * lin;
                // filters before the saturation (Pre)
                if lc_pre {
                    for b in &mut self.lc[s] {
                        input = b.run(input);
                    }
                }
                if hc_pre {
                    for b in &mut self.hc[s] {
                        input = b.run(input);
                    }
                }
                let (low, body) = if bypass_below {
                    let lo = self.split[s].run(input);
                    (lo, input - lo)
                } else {
                    (0.0, input)
                };
                let v = self.pre[s].run(body) * drive * squeeze;
                let h = &mut self.hyst[s];
                let y = self.os[s].run(v, |u| curve(model, style, u, h));
                let y = self.tone[s].lp(self.bump[s].run(self.post[s].run(y))) * comp / squeeze;
                self.dc[s] = flush(self.dc[s] + self.dck * (y - self.dc[s]));
                let wet = y - self.dc[s];
                let mixed = body * (1.0 - sat) + wet * sat + low;
                let mut y = self.filt[s].run(mixed);
                if !lc_pre {
                    for b in &mut self.lc[s] {
                        y = b.run(y);
                    }
                }
                if !hc_pre {
                    for b in &mut self.hc[s] {
                        y = b.run(y);
                    }
                }
                *x = dry * (1.0 - mix) + y * lout * mix;
            }
        }
    }
}

plugin_impl!(ChromaGlow);

#[cfg(test)]
mod cut_tests {
    use super::*;
    use lg_dsp::{Effect, Plugin};

    fn level(c: &mut ChromaGlow, hz: f32) -> f32 {
        let n = 9600;
        let mut l: Vec<f32> = (0..n).map(|i| 0.1 * (crate::util::TAU * hz * i as f32 / 48000.0).sin()).collect();
        let mut r = l.clone();
        c.clear();
        c.process(&mut l, &mut r);
        (l[n / 2..].iter().map(|x| x * x).sum::<f32>() / (n / 2) as f32).sqrt()
    }

    #[test]
    fn low_and_high_cut_slopes_and_models() {
        assert_eq!(MODELS, &["Retro Tube", "Modern Tube", "Magnetic", "Squeeze", "Analog Preamp"]);
        let mut c = ChromaGlow::new(48000.0);
        c.set(1014, 0.0);
        c.set(10, 0.0);
        let open = level(&mut c, 100.0);
        // Low Cut at 1 kHz: 100 Hz drops, more with a steeper slope
        c.set(17, 1.0);
        c.set(20, 1000.0);
        let gentle = level(&mut c, 100.0);
        c.set(1006, 3.0);
        let steep = level(&mut c, 100.0);
        assert!(gentle < open * 0.05 && steep < gentle * 0.01, "{open} {gentle} {steep}");
        // High Cut works Pre and Post
        c.set(17, 0.0);
        c.set(12, 1.0);
        c.set(15, 500.0);
        for place in [0.0, 1.0] {
            c.set(1002, place);
            assert!(level(&mut c, 8000.0) < level(&mut c, 100.0) * 0.01);
        }
        assert_eq!(STYLES[3], &["Soft Press", "Hard Press"]);
        assert_eq!(c.params().iter().find(|p| p.id == style_param_id(2)).unwrap().choices, &["Colorful", "Clean"]);
        // Mix 0 % is the dry signal
        c.set(1, 0.0);
        c.set(10, 100.0);
        c.set(1014, 100.0);
        c.set(9, 0.0);
        let dry = level(&mut c, 200.0);
        assert!((dry - 0.1 / 2f32.sqrt()).abs() < 1e-3, "{dry}");
        // Magnetic: the transformer (Colorful) adds low-end weight, Clean does not
        c.set(9, 100.0);
        c.set(1, 2.0);
        c.set(10, 0.0);
        c.set(1014, 100.0);
        c.set(1010, 0.0);
        let on = level(&mut c, 62.0);
        c.set(1010, 1.0);
        let off = level(&mut c, 62.0);
        assert!(on > off * 1.1, "{on} {off}");
        // Squeeze: Hard Press differs from Soft Press
        c.set(1, 3.0);
        c.set(10, 80.0);
        c.set(1011, 0.0);
        let soft = level(&mut c, 200.0);
        c.set(1011, 1.0);
        assert!((level(&mut c, 200.0) - soft).abs() > 1e-4);
        c.set(1, 4.0);
        // the Analog Preamp model runs and stays finite
        c.set(1, 4.0);
        c.set(10, 100.0);
        assert!(level(&mut c, 200.0).is_finite());
    }
}
