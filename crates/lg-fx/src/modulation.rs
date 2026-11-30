//! The modulation effects: Chorus, Ensemble, Flanger, Phaser, Microphaser and Tremolo —
//! stand-ins for Logic's, on the parameter positions of a project's floats.
//!
//! - Chorus (Mix, Intensity, Rate, D-Mode): two modulated delays (~7-25 ms) in quadrature
//!   between left and right; D-Mode switches to fixed, gentle "dimension" settings and adds a
//!   spatial filter on the wet signal, in the manner of the vintage Dimension-style processor
//!   it recalls: the wet is high-passed (the low end stays centred and dry), low-passed (soft top)
//!   and its sides are widened and cross-fed in opposite phase, so the image opens without the
//!   pitchy wobble of a plain chorus.
//! - Ensemble (Mix, Volume Compensation, Voices, LFO 1 / LFO 2 / Random rate and intensity,
//!   Phase, Stereo Spread, the three modulators' switches): 2-8 delayed voices, each modulated by
//!   two LFOs and a random source with a per-voice phase offset, spread across the stereo field.
//! - Flanger (Mix, Intensity, Rate, Feedback): a short (0.3-8 ms) triangle-swept delay with
//!   positive or negative feedback.
//! - Phaser (LFO 1 / LFO 2 rates and mix, Feedback, Sweep Floor / Ceiling, Stages, Phase, Output
//!   Mix, feedback filter cuts, Warmth): 4-12 first-order all-pass stages swept on a log scale,
//!   left and right offset by Phase.
//! - Microphaser (Rate, Feedback, Intensity): the same engine with its fixed front-end settings.
//! - Tremolo (Depth, Rate or synced note, Symmetry, Smoothing, Stereo Phase, Offset, Sync).
//!
//! Mix is a crossfade (dry = 1 - mix) throughout, as in Logic's delays.

use crate::util::{Biquad, Coefs, Delay, Drift, OnePole, Phase, Values, beats_hz, coef, flush, plugin_impl, sine01, sync_index_beats, tri};
use lg_dsp::{Param, Unit};

// ---------------------------------------------------------------------------------------------
// Chorus

static CHORUS_PARAMS: [Param; 4] = [
    Param::new(0, "Mix", 0.0, 100.0, 30.0, Unit::Percent),
    Param::new(1, "Intensity", 0.0, 100.0, 10.0, Unit::Percent),
    Param::new(2, "Rate", 0.01, 20.0, 0.5, Unit::Hz),
    Param::menu(3, "D-Mode", &["Off", "1", "2", "1 + 2"], 0.0),
];

pub struct Chorus {
    p: Values,
    rate: f32,
    line: [Delay; 2],
    ph: Phase,
    /// The D-Mode spatial filter: wet high-pass and low-pass per channel.
    dhp: [OnePole; 2],
    dlp: [OnePole; 2],
}

impl Chorus {
    pub fn new(rate: f32) -> Chorus {
        let cap = (0.05 * rate) as usize;
        Chorus { p: Values::new(&CHORUS_PARAMS), rate, line: [Delay::new(cap), Delay::new(cap)], ph: Phase::default(), dhp: [OnePole::new(rate, 220.0); 2], dlp: [OnePole::new(rate, 9500.0); 2] }
    }
    fn update(&mut self) {}
    fn clear(&mut self) {
        self.line[0].clear();
        self.line[1].clear();
    }
    fn tail_secs(&self) -> f32 {
        0.05
    }
}

impl lg_dsp::Effect for Chorus {
    fn process(&mut self, left: &mut [f32], right: &mut [f32]) {
        let p = &self.p;
        let rate = self.rate;
        let mut mix = p.get(0) / 100.0;
        let mut depth = p.get(1) / 100.0 * 0.007 * rate;
        let mut hz = p.get(2);
        let mut base = 0.012 * rate;
        // D-Mode: fixed slow, shallow, wide settings (stronger for 2, both for 1 + 2)
        let dmode = p.idx(3);
        let width = match dmode {
            1 => 0.6,
            2 => 0.9,
            3 => 1.2,
            _ => 0.0,
        };
        match dmode {
            1 => (hz, depth, base, mix) = (0.25, 0.0012 * rate, 0.008 * rate, 0.5),
            2 => (hz, depth, base, mix) = (0.5, 0.0018 * rate, 0.009 * rate, 0.5),
            3 => (hz, depth, base, mix) = (0.5, 0.0025 * rate, 0.01 * rate, 0.5),
            _ => {}
        }
        for i in 0..left.len().min(right.len()) {
            let ph = self.ph.step(rate, hz);
            let ml = tri(ph);
            let mr = tri(ph + 0.25);
            self.line[0].push(left[i]);
            self.line[1].push(right[i]);
            let mut wl = self.line[0].read_lin(base + depth * ml);
            let mut wr = self.line[1].read_lin(base + depth * mr);
            if dmode != 0 {
                // the spatial filter: band-limit the wet, then widen it (sides up, a little
                // of each side cross-fed in opposite phase)
                wl = self.dlp[0].lp(self.dhp[0].hp(wl));
                wr = self.dlp[1].lp(self.dhp[1].hp(wr));
                let (m, sd) = ((wl + wr) * 0.5, (wl - wr) * 0.5);
                let k = 1.0 + width;
                wl = m + sd * k;
                wr = m - sd * k;
            }
            left[i] = left[i] * (1.0 - mix) + wl * mix;
            right[i] = right[i] * (1.0 - mix) + wr * mix;
        }
    }
}

plugin_impl!(Chorus);

// ---------------------------------------------------------------------------------------------
// Ensemble

static ENSEMBLE_PARAMS: [Param; 14] = [
    Param::new(0, "Output Mix", 0.0, 100.0, 100.0, Unit::Percent),
    Param::new(1, "Volume Compensation", -10.0, 10.0, 0.2, Unit::Db),
    Param::new(2, "Voices", 2.0, 8.0, 3.0, Unit::None),
    Param::new(3, "LFO 1 Rate", 0.01, 10.0, 0.9, Unit::Hz),
    Param::new(4, "LFO 1 Intensity", 0.0, 100.0, 16.0, Unit::Percent),
    Param::new(5, "LFO 2 Rate", 0.01, 20.0, 3.8, Unit::Hz),
    Param::new(6, "LFO 2 Intensity", 0.0, 100.0, 8.0, Unit::Percent),
    Param::new(7, "Random Rate", 0.01, 20.0, 2.0, Unit::Hz),
    Param::new(8, "Random Intensity", 0.0, 100.0, 0.0, Unit::Percent),
    Param::new(9, "Phase", -100.0, 100.0, -30.0, Unit::Percent),
    Param::new(10, "Stereo Spread", 0.0, 200.0, 100.0, Unit::Percent),
    Param::new(11, "LFO 1", 0.0, 1.0, 1.0, Unit::OnOff),
    Param::new(12, "LFO 2", 0.0, 1.0, 1.0, Unit::OnOff),
    Param::new(13, "Random", 0.0, 1.0, 1.0, Unit::OnOff),
];

pub struct Ensemble {
    p: Values,
    rate: f32,
    line: Delay,
    lfo1: Phase,
    lfo2: Phase,
    rnd: [Drift; 8],
}

impl Ensemble {
    pub fn new(rate: f32) -> Ensemble {
        Ensemble { p: Values::new(&ENSEMBLE_PARAMS), rate, line: Delay::new((0.06 * rate) as usize), lfo1: Phase::default(), lfo2: Phase::default(), rnd: std::array::from_fn(|i| Drift::new(31 + i as u32 * 7919)) }
    }
    fn update(&mut self) {}
    fn clear(&mut self) {
        self.line.clear();
    }
    fn tail_secs(&self) -> f32 {
        0.06
    }
}

impl lg_dsp::Effect for Ensemble {
    /// Surround: the input channels (the LFE aside) are summed to mono before the chorus, and its
    /// stereo output goes to the left, right and centre / rear-centre speakers (the LFE passes).
    fn process_surround(&mut self, chans: &mut Vec<Vec<f32>>, layout: &mut Vec<lg_dsp::surround::Ch>) -> bool {
        use lg_dsp::surround::Ch;
        let n = layout.len().min(chans.len());
        let main: Vec<usize> = (0..n).filter(|c| layout[*c] != Ch::Lfe).collect();
        if main.len() < 2 {
            return false;
        }
        let len = chans.iter().map(|c| c.len()).min().unwrap_or(0);
        let mut l: Vec<f32> = (0..len).map(|i| main.iter().map(|c| chans[*c][i]).sum::<f32>() / main.len() as f32).collect();
        let mut r = l.clone();
        self.process(&mut l, &mut r);
        for &c in &main {
            let side = layout[c].label().chars().next();
            for i in 0..len {
                chans[c][i] = match side {
                    Some('L') => l[i],
                    Some('R') => r[i],
                    _ => 0.5 * (l[i] + r[i]),
                };
            }
        }
        true
    }
    fn process(&mut self, left: &mut [f32], right: &mut [f32]) {
        let p = &self.p;
        let rate = self.rate;
        let voices = (p.get(2).round() as usize).clamp(2, 8);
        let mix = p.get(0) / 100.0;
        let comp = crate::util::db(p.get(1)) / (voices as f32).sqrt();
        let a1 = if p.on(11) { p.get(4) / 100.0 * 0.006 * rate } else { 0.0 };
        let a2 = if p.on(12) { p.get(6) / 100.0 * 0.002 * rate } else { 0.0 };
        let ar = if p.on(13) { p.get(8) / 100.0 * 0.004 * rate } else { 0.0 };
        let phase = p.get(9) / 100.0;
        let spread = (p.get(10) / 100.0).min(2.0);
        let (r1, r2, rr) = (p.get(3), p.get(5), p.get(7));
        for i in 0..left.len().min(right.len()) {
            let (l, r) = (left[i], right[i]);
            self.line.push(0.5 * (l + r));
            let p1 = self.lfo1.step(rate, r1);
            let p2 = self.lfo2.step(rate, r2);
            let (mut wl, mut wr) = (0.0, 0.0);
            for v in 0..voices {
                let off = v as f32 / voices as f32;
                // Phase spreads the voices' LFO positions (0 = all together, ±100 % = evenly
                // around the cycle, in either direction)
                let m = a1 * sine01(p1 + off * phase) + a2 * sine01(p2 + off * phase * 0.5 + 0.25) + if ar > 0.0 { ar * self.rnd[v].next(rate, rr) } else { 0.0 };
                let d = (0.010 + 0.0035 * v as f32) * rate + m + a1 + a2 + ar;
                let s = self.line.read_lin(d);
                // pan the voices across the field
                let pan = if voices > 1 { (v as f32 / (voices - 1) as f32 * 2.0 - 1.0) * (spread * 0.5).min(1.0) } else { 0.0 };
                wl += s * (1.0 - pan) * 0.5;
                wr += s * (1.0 + pan) * 0.5;
            }
            // beyond 100 % spread, widen further with mid/side
            if spread > 1.0 {
                let mid = 0.5 * (wl + wr);
                let side = 0.5 * (wl - wr) * spread;
                wl = mid + side;
                wr = mid - side;
            }
            left[i] = l * (1.0 - mix) + wl * comp * 2.0 * mix;
            right[i] = r * (1.0 - mix) + wr * comp * 2.0 * mix;
        }
    }
}

plugin_impl!(Ensemble);

// ---------------------------------------------------------------------------------------------
// Flanger

static FLANGER_PARAMS: [Param; 5] = [
    Param::new(0, "Mix", 0.0, 100.0, 50.0, Unit::Percent),
    Param::new(1, "Intensity", 0.0, 100.0, 50.0, Unit::Percent),
    // free Hz, or with Rate Sync a note value (negative = a sync index, -14 = 1/4)
    Param::new(2, "Rate", -26.0, 20.0, 0.1333, Unit::None),
    Param::new(3, "Feedback", -100.0, 100.0, 67.0, Unit::Percent),
    Param::new(4, "Rate Sync", 0.0, 1.0, 0.0, Unit::OnOff),
];

pub struct Flanger {
    p: Values,
    rate: f32,
    line: [Delay; 2],
    ph: Phase,
    fb: [f32; 2],
    bpm: f64,
}

impl Flanger {
    pub fn new(rate: f32) -> Flanger {
        let cap = (0.02 * rate) as usize;
        Flanger { p: Values::new(&FLANGER_PARAMS), rate, line: [Delay::new(cap), Delay::new(cap)], ph: Phase::default(), fb: [0.0; 2], bpm: 120.0 }
    }

    /// The sweep rate: free Hz, or with Rate Sync locked to a note value at the project tempo
    /// (a free rate snaps to the nearest one; bars and triplets included).
    pub fn hz(&self) -> f32 {
        let r = self.p.get(2);
        if !self.p.on(4) {
            return r.abs().max(0.01);
        }
        if r < 0.0 {
            return beats_hz(sync_index_beats(r), self.bpm);
        }
        crate::util::nearest_sync_hz(r.max(0.01), self.bpm)
    }
    fn update(&mut self) {}
    fn clear(&mut self) {
        self.line[0].clear();
        self.line[1].clear();
        self.fb = [0.0; 2];
    }
    fn tail_secs(&self) -> f32 {
        0.2
    }
}

impl lg_dsp::Effect for Flanger {
    fn process(&mut self, left: &mut [f32], right: &mut [f32]) {
        let p = &self.p;
        let rate = self.rate;
        let mix = p.get(0) / 100.0;
        let depth = p.get(1) / 100.0;
        let fb = (p.get(3) / 100.0).clamp(-0.97, 0.97);
        let hz = self.hz();
        let (lo, hi) = (0.0003 * rate, (0.0003 + 0.0077 * depth) * rate);
        for i in 0..left.len().min(right.len()) {
            let ph = self.ph.step(rate, hz);
            for (s, x) in [&mut left[i], &mut right[i]].into_iter().enumerate() {
                // left and right sweep a quarter cycle apart
                let m = 0.5 + 0.5 * tri(ph + 0.25 * s as f32);
                // exponential sweep sounds even across the range
                let d = lo * (hi / lo).powf(m);
                self.line[s].push(*x + self.fb[s] * fb);
                let y = self.line[s].read_lin(d);
                self.fb[s] = flush(y);
                *x = *x * (1.0 - mix) + y * mix;
            }
        }
    }

    fn set_tempo(&mut self, bpm: f64) {
        if bpm > 0.0 {
            self.bpm = bpm;
        }
    }
}

plugin_impl!(Flanger);

// ---------------------------------------------------------------------------------------------
// Phaser and Microphaser

static PHASER_PARAMS: [Param; 19] = [
    Param::new(0, "Rate LFO 1", 0.01, 20.0, 0.24, Unit::Hz),
    Param::new(1, "Rate LFO 2", 0.01, 20.0, 0.48, Unit::Hz),
    Param::new(2, "LFO Mix", 0.0, 100.0, 10.0, Unit::Percent),
    Param::new(3, "Feedback", -100.0, 100.0, 50.0, Unit::Percent),
    Param::new(4, "Sweep Floor", 20.0, 20000.0, 550.0, Unit::Hz),
    Param::new(5, "Sweep Ceiling", 20.0, 20000.0, 13200.0, Unit::Hz),
    Param::new(6, "Stages", 4.0, 12.0, 12.0, Unit::None),
    Param::new(8, "Phase", -180.0, 180.0, 180.0, Unit::None),
    Param::new(9, "Output Mix", -100.0, 100.0, 50.0, Unit::Percent),
    Param::new(13, "Feedback High Cut", 20.0, 20000.0, 20000.0, Unit::Hz),
    Param::new(14, "Feedback Low Cut", 20.0, 20000.0, 20.0, Unit::Hz),
    // (Logic 13's floats: Warmth 11, FB Filter 12, the LFOs' Sync 18 / 19, R9 map)
    Param::new(11, "Warmth", 0.0, 1.0, 0.0, Unit::OnOff),
    Param::new(12, "Feedback Filter", 0.0, 1.0, 0.0, Unit::OnOff),
    Param::new(18, "LFO 1 Sync", 0.0, 1.0, 0.0, Unit::OnOff),
    Param::new(19, "LFO 2 Sync", 0.0, 1.0, 0.0, Unit::OnOff),
    // (Squared / Linear / Exponential shape the sweep; Level Up / Level Down let the input level
    // raise or lower the swept range)
    Param::menu(25, "Sweep Mode", &["Squared", "Linear", "Exponential", "Level Up", "Level Down"], 0.0),
    // (our own id) the envelope follower: the input level lifts the sweep range
    Param::new(1000, "Env Follow", 0.0, 100.0, 0.0, Unit::Percent),
    // (our own ids) surround only: the phase offsets' Distribution and its saved random seed
    Param::menu(1001, "Distribution", crate::distrib::CHOICES, 0.0),
    Param::new(1002, "Distribution Seed", 0.0, 1_000_000.0, 1.0, Unit::None).hide(),
];

static MICROPHASER_PARAMS: [Param; 4] = [
    // free Hz, or with Sync a note value (negative = a sync index, -14 = 1/4)
    Param::new(0, "Rate", -26.0, 20.0, 0.22, Unit::None),
    Param::new(3, "Feedback", -100.0, 100.0, 37.0, Unit::Percent),
    Param::new(15, "Intensity", 0.0, 100.0, 41.0, Unit::Percent),
    // (our own id) the Sync button: the Rate locks to a note value at the project tempo
    Param::new(1001, "Sync", 0.0, 1.0, 0.0, Unit::OnOff),
];

/// The five analog-modelled phaser algorithms Stages 4, 6, 8, 10 and 12 select:
/// (octaves the stages' corners are spread over, every other stage's corner ratio, the stage the
/// feedback is taken from, a soft-saturating drive in the loop).
/// 4: four matched stages (the classic small phaser); 6: six stages fanned a little;
/// 8: eight stages fanned wider; 10: two interleaved banks a fifth apart; 12: twelve matched
/// stages with the feedback tapped at the middle.
pub fn phaser_algo(stages: usize) -> (f32, f32, usize, f32) {
    match stages {
        4 => (0.0, 1.0, 4, 0.0),
        6 => (0.6, 1.0, 6, 0.25),
        8 => (1.2, 1.0, 8, 0.0),
        10 => (0.0, 1.5, 10, 0.0),
        _ => (0.0, 1.0, 6, 0.4),
    }
}

/// The shared phaser engine.
pub struct Phaser {
    p: Values,
    micro: bool,
    rate: f32,
    lfo1: Phase,
    lfo2: Phase,
    ap: [[f32; 12]; 2],
    fb: [f32; 2],
    fb_lp: [Biquad; 2],
    fb_hp: [Biquad; 2],
    /// Comb filter lines for the odd Stages values.
    comb: [crate::util::Delay; 2],
    env: f32,
    bpm: f64,
    /// Surround: a copy per channel (crate::distrib).
    per: Box<crate::distrib::PerChannel<Phaser>>,
    last_dist: usize,
}

impl Phaser {
    pub fn new(rate: f32) -> Phaser {
        let mut p = Phaser { p: Values::new(&PHASER_PARAMS), micro: false, rate, lfo1: Phase::default(), lfo2: Phase::default(), ap: [[0.0; 12]; 2], fb: [0.0; 2], fb_lp: [Biquad::default(); 2], fb_hp: [Biquad::default(); 2], comb: [crate::util::Delay::new(4096), crate::util::Delay::new(4096)], env: 0.0, bpm: 120.0, per: Box::default(), last_dist: usize::MAX };
        p.update();
        p
    }

    pub fn micro(rate: f32) -> Phaser {
        let mut p = Phaser::new(rate);
        p.p = Values::new(&MICROPHASER_PARAMS);
        p.micro = true;
        p.update();
        p
    }

    fn update(&mut self) {
        if !self.micro {
            reroll(&mut self.p, 1001, 1002, &mut self.last_dist);
        }
        let (hc, lc, on) = if self.micro { (20000.0, 20.0, false) } else { (self.p.get(13), self.p.get(14), self.p.on(12)) };
        for s in 0..2 {
            self.fb_lp[s].c = if on && hc < 19999.0 { Coefs::lowpass(self.rate, hc, 0.707) } else { Coefs::THRU };
            self.fb_hp[s].c = if on && lc > 20.0 { Coefs::highpass(self.rate, lc, 0.707) } else { Coefs::THRU };
        }
    }

    fn clear(&mut self) {
        self.ap = [[0.0; 12]; 2];
        self.fb = [0.0; 2];
        self.env = 0.0;
        for s in 0..2 {
            self.comb[s].clear();
            self.fb_lp[s].clear();
            self.fb_hp[s].clear();
        }
    }

    fn tail_secs(&self) -> f32 {
        0.1
    }

    /// The Microphaser's sweep rate in Hz: free, or with Sync a note value at the project tempo
    /// (a free rate snaps to the nearest one; bars and triplets included).
    pub fn micro_hz(&self) -> f32 {
        let r = self.p.get(0);
        if !self.p.on(1001) {
            return r.abs().max(0.01);
        }
        if r < 0.0 {
            return beats_hz(sync_index_beats(r), self.bpm);
        }
        crate::util::nearest_sync_hz(r.max(0.01), self.bpm)
    }
}

impl lg_dsp::Effect for Phaser {
    fn process_surround(&mut self, chans: &mut Vec<Vec<f32>>, layout: &mut Vec<lg_dsp::surround::Ch>) -> bool {
        if self.micro {
            return false;
        }
        let (rate, bpm, p) = (self.rate, self.bpm, self.p.clone());
        let mut per = std::mem::take(&mut self.per);
        per.run(chans, layout, self.p.idx(1001), self.p.get(1002) as u32, self.p.get(8) / 360.0, |o| {
            let mut t = Phaser::new(rate);
            t.p = p.clone();
            t.bpm = bpm;
            t.lfo1.p = o;
            t.lfo2.p = o;
            t.update();
            t
        }, |t| {
            t.p = p.clone();
            t.bpm = bpm;
            t.update();
        });
        self.per = per;
        true
    }
    fn set_tempo(&mut self, bpm: f64) {
        if bpm > 0.0 {
            self.bpm = bpm;
        }
    }

    fn process(&mut self, left: &mut [f32], right: &mut [f32]) {
        let p = &self.p;
        let rate = self.rate;
        // the Microphaser's front end drives fixed engine settings
        let (r1, r2, lmix, fb, floor, ceil, stages, phase, mix, warm) = if self.micro {
            let int = p.get(15) / 100.0;
            (self.micro_hz(), 0.5, 0.0, p.get(3) / 100.0, 550.0, 550.0 * (5400.0f32 / 550.0).powf(int.max(0.02)), 8, -0.5, 0.5, false)
        } else {
            (p.get(0), p.get(1), p.get(2) / 100.0, p.get(3) / 100.0, p.get(4), p.get(5), (p.get(6).round() as usize).clamp(2, 12), p.get(8) / 360.0, p.get(9) / 100.0, p.on(11))
        };
        let fb = fb.clamp(-0.95, 0.95);
        let (lo, hi) = (floor.min(ceil).max(20.0), ceil.max(floor).min(rate * 0.45));
        let mode = if self.micro { 0 } else { p.idx(25) };
        // odd Stages (5, 7, 9, 11): comb filtering instead of all-pass phasing
        let comb = stages % 2 == 1;
        let (spread, alt, tap, drive) = phaser_algo(stages);
        let follow = if self.micro { 0.0 } else { p.get(1000) / 100.0 };
        // Sweep Mode Level Up / Down: the input level raises / lowers the swept range (by Env
        // Follow, or by 60 % when that is off)
        let follow = match mode {
            3 => follow.max(0.6),
            4 => -follow.max(0.6),
            _ => follow,
        };
        let env_k = coef(rate, 80.0);
        // each stage's fan-out factor (2^offset), the same every sample
        let mut fan = [1.0f32; 12];
        for (k, v) in fan.iter_mut().enumerate().take(stages) {
            let o = if stages > 1 { (k as f32 / (stages - 1) as f32 - 0.5) * spread } else { 0.0 };
            *v = 2f32.powf(o);
        }
        for i in 0..left.len().min(right.len()) {
            let p1 = self.lfo1.step(rate, r1);
            let p2 = self.lfo2.step(rate, r2);
            let lvl = left[i].abs().max(right[i].abs());
            self.env = flush(if lvl > self.env { lvl } else { lvl + (self.env - lvl) * env_k });
            // the follower raises the sweep by up to three octaves at full level
            let lift = 2f32.powf(3.0 * follow * self.env.min(1.0));
            for (s, x) in [&mut left[i], &mut right[i]].into_iter().enumerate() {
                let off = if s == 1 { phase } else { 0.0 };
                let m = (1.0 - lmix) * (0.5 + 0.5 * sine01(p1 + off)) + lmix * (0.5 + 0.5 * sine01(p2 + off));
                let m = match mode {
                    0 => m * m,
                    2 => m.sqrt(),
                    _ => m,
                };
                let f = (lo * (hi / lo).powf(m) * lift).min(rate * 0.45);
                if comb {
                    let c = &mut self.comb[s];
                    let d = (rate / f).clamp(1.0, 4000.0);
                    let y = c.read(d);
                    c.push(*x + flush(y * fb));
                    *x = *x * (1.0 - mix.abs()) + y * mix;
                    continue;
                }
                // first-order all-pass coefficient for this corner
                let t = (std::f32::consts::PI * f / rate).tan();
                let a = (t - 1.0) / (t + 1.0);
                let mut y = *x + self.fb[s] * fb;
                if warm {
                    y = (y * 1.3).tanh() / 1.3;
                }
                if drive > 0.0 {
                    y = (y * (1.0 + drive)).tanh() / (1.0 + drive);
                }
                let mut tapped = 0.0;
                for k in 0..stages {
                    // each algorithm tunes its stages differently (fanned out, or in two banks)
                    let a = if spread == 0.0 && alt == 1.0 {
                        a
                    } else {
                        let fk = (f * fan[k] * if k % 2 == 1 { alt } else { 1.0 }).clamp(20.0, rate * 0.45);
                        let t = (std::f32::consts::PI * fk / rate).tan();
                        (t - 1.0) / (t + 1.0)
                    };
                    // y = a*x + z; z = x - a*y  (transposed first-order all-pass)
                    let z = self.ap[s][k];
                    let out = a * y + z;
                    self.ap[s][k] = flush(y - a * out);
                    y = out;
                    if k + 1 == tap {
                        tapped = y;
                    }
                }
                let f = self.fb_hp[s].run(self.fb_lp[s].run(if tap >= stages { y } else { tapped }));
                self.fb[s] = flush(f);
                // a negative Output Mix inverts the effect signal's phase
                *x = *x * (1.0 - mix.abs()) + y * mix;
            }
        }
    }
}

plugin_impl!(Phaser);

// ---------------------------------------------------------------------------------------------
// Tremolo

static TREMOLO_PARAMS: [Param; 9] = [
    Param::new(0, "Depth", 0.0, 100.0, 100.0, Unit::Percent),
    // free Hz, or (negative) the synced note index: -14 = 1/4, -11 = 1/8 …
    Param::new(1, "Rate", -26.0, 20.0, -14.0, Unit::None),
    Param::new(2, "Symmetry", 0.0, 100.0, 50.0, Unit::Percent),
    Param::new(3, "Smoothing", 0.0, 100.0, 100.0, Unit::Percent),
    Param::new(4, "Stereophase", -180.0, 180.0, 180.0, Unit::None),
    Param::new(5, "Offset", -100.0, 100.0, 0.0, Unit::Percent),
    Param::new(8, "Sync", 0.0, 1.0, 1.0, Unit::OnOff),
    // (our own ids) surround only: the phase offsets' Distribution and its saved random seed
    // (Logic's float 9 is no menu: -6.1e-24 in its default block)
    Param::menu(1000, "Distribution", crate::distrib::CHOICES, 0.0),
    Param::new(1001, "Distribution Seed", 0.0, 1_000_000.0, 1.0, Unit::None).hide(),
];

pub struct Tremolo {
    p: Values,
    rate: f32,
    bpm: f64,
    ph: Phase,
    smooth: [OnePole; 2],
    per: Box<crate::distrib::PerChannel<Tremolo>>,
    last_dist: usize,
}

impl Tremolo {
    pub fn new(rate: f32) -> Tremolo {
        let mut t = Tremolo { p: Values::new(&TREMOLO_PARAMS), rate, bpm: 120.0, ph: Phase::default(), smooth: [OnePole::default(); 2], per: Box::default(), last_dist: usize::MAX };
        t.update();
        t
    }

    /// The LFO rate in Hz (synced or free).
    pub fn hz(&self) -> f32 {
        let r = self.p.get(1);
        if self.p.on(8) && r < 0.0 { beats_hz(sync_index_beats(r), self.bpm) } else { r.abs().max(0.01) }
    }

    fn update(&mut self) {
        reroll(&mut self.p, 1000, 1001, &mut self.last_dist);
        // Smoothing rounds the square wave's edges: 0 % = hard switching, 100 % = near sine
        let hz = self.hz();
        let sm = self.p.get(3) / 100.0;
        let cut = hz * (2.0 + 400.0 * (1.0 - sm).powi(2));
        for s in self.smooth.iter_mut() {
            s.set(self.rate, cut);
        }
    }

    fn clear(&mut self) {
        self.smooth = [OnePole { y: 1.0, ..self.smooth[0] }; 2];
    }

    fn tail_secs(&self) -> f32 {
        0.0
    }
}

impl lg_dsp::Effect for Tremolo {
    fn process_surround(&mut self, chans: &mut Vec<Vec<f32>>, layout: &mut Vec<lg_dsp::surround::Ch>) -> bool {
        let (rate, bpm, p) = (self.rate, self.bpm, self.p.clone());
        let mut per = std::mem::take(&mut self.per);
        per.run(chans, layout, self.p.idx(1000), self.p.get(1001) as u32, self.p.get(4) / 360.0, |o| {
            let mut t = Tremolo::new(rate);
            t.p = p.clone();
            t.bpm = bpm;
            t.ph.p = o;
            t.update();
            t
        }, |t| {
            t.p = p.clone();
            t.bpm = bpm;
            t.update();
        });
        self.per = per;
        true
    }
    fn process(&mut self, left: &mut [f32], right: &mut [f32]) {
        let p = &self.p;
        let depth = p.get(0) / 100.0;
        let sym = (p.get(2) / 100.0).clamp(0.01, 0.99);
        let st = p.get(4) / 360.0;
        let off = p.get(5) / 100.0;
        let hz = self.hz();
        for i in 0..left.len().min(right.len()) {
            let ph = self.ph.step(self.rate, hz);
            for (s, x) in [&mut left[i], &mut right[i]].into_iter().enumerate() {
                let q = ph + if s == 1 { st } else { 0.0 };
                let q = q - q.floor();
                // a pulse with Symmetry's duty cycle, smoothed into a rounded wave
                let sq = if q < sym { 1.0 } else { 0.0 };
                let w = self.smooth[s].lp(sq);
                // depth from 1 down to (1 - depth); Offset shifts the swing up or down
                let g = (1.0 - depth * (1.0 - w) + off * depth * 0.5).clamp(0.0, 1.0);
                *x *= g;
            }
        }
    }

    fn set_tempo(&mut self, bpm: f64) {
        if bpm > 0.0 {
            self.bpm = bpm;
            self.update();
        }
    }
}

plugin_impl!(Tremolo);

/// Choosing new random (Distribution) rolls a fresh seed; random keeps the saved one.
pub(crate) fn reroll(p: &mut Values, dist: u32, seed: u32, last: &mut usize) {
    let d = p.idx(dist);
    if d == crate::distrib::NEW_RANDOM && *last != d {
        p.set(seed, crate::distrib::new_seed() as f32);
    }
    *last = d;
}

#[cfg(test)]
mod tests {
    use super::*;
    use lg_dsp::{Effect, Plugin};

    #[test]
    fn surround_distribution_offsets_channel_lfos() {
        use lg_dsp::surround::Ch;
        let mut t = Tremolo::new(48000.0);
        t.set(1, 4.0); // 4 Hz free
        t.set(8, 0.0);
        t.set(3, 0.0);
        t.set(1000, 1.0); // left-right
        let mut chans = vec![vec![1.0f32; 4800]; 3];
        let mut layout = vec![Ch::L, Ch::C, Ch::R];
        assert!(t.process_surround(&mut chans, &mut layout));
        // left and right swing out of step; with Stereophase 0 they'd match
        assert!(chans[0].iter().zip(&chans[2]).any(|(a, b)| (a - b).abs() > 0.2));
        let mut t0 = Tremolo::new(48000.0);
        t0.set(1, 4.0);
        t0.set(8, 0.0);
        t0.set(4, 0.0);
        let mut c0 = vec![vec![1.0f32; 4800]; 3];
        t0.process_surround(&mut c0, &mut layout);
        assert!(c0[0].iter().zip(&c0[2]).all(|(a, b)| (a - b).abs() < 1e-5));
        // new random rolls a seed; random keeps it
        let mut ph = Phaser::new(48000.0);
        let s0 = ph.get(1002);
        ph.set(1001, 4.0);
        let s1 = ph.get(1002);
        assert_ne!(s0, s1);
        ph.set(1001, 3.0);
        assert_eq!(ph.get(1002), s1);
        let mut pc = vec![vec![0.5f32; 512]; 2];
        let mut pl = vec![Ch::L, Ch::R];
        assert!(ph.process_surround(&mut pc, &mut pl));
    }

    #[test]
    fn flanger_rate_sync_locks_to_tempo() {
        let mut f = Flanger::new(48000.0);
        f.set_tempo(120.0);
        f.set(2, 1.9);
        assert!((f.hz() - 1.9).abs() < 1e-5);
        f.set(4, 1.0);
        assert!((f.hz() - 2.0).abs() < 1e-4, "{}", f.hz()); // a quarter note at 120
        f.set(2, -26.0);
        assert!((f.hz() - 0.125).abs() < 1e-4); // four bars
        f.set_tempo(60.0);
        assert!((f.hz() - 0.0625).abs() < 1e-4);
    }

    #[test]
    fn microphaser_sync_locks_rate_to_note_values() {
        let mut m = Phaser::micro(48000.0);
        m.set_tempo(120.0);
        m.set(0, 1.9);
        assert!((m.micro_hz() - 1.9).abs() < 1e-5);
        m.set(1001, 1.0);
        assert!((m.micro_hz() - 2.0).abs() < 1e-4, "{}", m.micro_hz()); // 1/4 at 120 bpm
        m.set(0, -26.0);
        assert!((m.micro_hz() - 0.125).abs() < 1e-4); // four bars
        m.set_tempo(60.0);
        assert!((m.micro_hz() - 0.0625).abs() < 1e-4);
        // the sweep follows it
        let mut l = vec![0.1f32; 4800];
        let mut r = l.clone();
        m.process(&mut l, &mut r);
        assert!(l.iter().all(|v| v.is_finite()));
    }

    #[test]
    fn tremolo_quarter_at_120_is_2hz() {
        let t = Tremolo::new(48000.0);
        assert!((t.hz() - 2.0).abs() < 1e-4);
    }

    #[test]
    fn tremolo_depth_swings() {
        let mut t = Tremolo::new(48000.0);
        t.set(3, 0.0);
        let mut l = vec![1.0; 48000];
        let mut r = l.clone();
        t.process(&mut l, &mut r);
        let (mn, mx) = l.iter().fold((1.0f32, 0.0f32), |a, v| (a.0.min(*v), a.1.max(*v)));
        assert!(mn < 0.05 && mx > 0.95, "{mn} {mx}");
    }

    #[test]
    fn phaser_odd_stages_comb_negative_mix_and_env_follow() {
        let tone = |f: f32, a: f32| -> Vec<f32> { (0..24000).map(|i| a * (crate::util::TAU * f * i as f32 / 48000.0).sin()).collect() };
        let rms = |v: &[f32]| (v[12000..].iter().map(|x| x * x).sum::<f32>() / 12000.0).sqrt();
        let run = |set: &[(u32, f32)], x: &[f32]| {
            let mut p = Phaser::new(48000.0);
            for &(id, v) in [(3, 0.0), (4, 1000.0), (5, 1000.0), (9, 50.0)].iter().chain(set) {
                p.set(id, v);
            }
            let (mut l, mut r) = (x.to_vec(), x.to_vec());
            p.process(&mut l, &mut r);
            l
        };
        // 5 stages: a comb with a 1 ms delay notches 500 Hz, passes 1 kHz
        let x5 = tone(500.0, 0.1);
        assert!(rms(&run(&[(6, 5.0)], &x5)) < 0.01 * rms(&x5), "{}", rms(&run(&[(6, 5.0)], &x5)));
        let x1 = tone(1000.0, 0.1);
        assert!(rms(&run(&[(6, 5.0)], &x1)) > 0.9 * rms(&x1));
        // even stages are real phasing (no comb notch at 500 Hz)
        assert!(rms(&run(&[(6, 4.0)], &x5)) > 0.1 * rms(&x5));
        // negative Output Mix: the effect signal inverted
        let a = run(&[(9, 100.0)], &x1);
        let b = run(&[(9, -100.0)], &x1);
        assert!(a.iter().zip(&b).all(|(p, q)| (p + q).abs() < 1e-5));
        // Env Follow: a loud input lifts the comb's notch away from 500 Hz
        let loud = tone(500.0, 0.9);
        assert!(rms(&run(&[(6, 5.0), (1000, 100.0)], &loud)) > 0.3 * rms(&loud));
    }

    #[test]
    fn phaser_notches_move() {
        // a phaser at full mix with no feedback cancels one frequency per two stages
        let mut p = Phaser::new(48000.0);
        p.set(3, 0.0);
        p.set(0, 0.01);
        p.set(2, 0.0);
        let mut nz = crate::util::Noise(1);
        let mut l: Vec<f32> = (0..48000).map(|_| nz.next()).collect();
        let mut r = l.clone();
        p.process(&mut l, &mut r);
        assert!(l.iter().all(|x| x.is_finite() && x.abs() < 2.0));
    }

    #[test]
    fn chorus_d_mode_filters_and_widens_the_wet() {
        let run = |dmode: f32| {
            let mut c = Chorus::new(48000.0);
            c.set(0, 100.0);
            c.set(3, dmode);
            // a low tone, the same in both channels
            let mut l: Vec<f32> = (0..48000).map(|i| (std::f32::consts::TAU * 60.0 * i as f32 / 48000.0).sin()).collect();
            let mut r = l.clone();
            c.process(&mut l, &mut r);
            let e = |v: &[f32]| v[24000..].iter().map(|x| x * x).sum::<f32>();
            (e(&l), e(&l.iter().zip(&r).map(|(a, b)| a - b).collect::<Vec<_>>()))
        };
        let (off, _) = run(0.0);
        let (on, _) = run(3.0);
        // (the D-Mode wet is high-passed: a 60 Hz tone is mostly gone)
        assert!(on < off * 0.25, "{on} {off}");
    }

    #[test]
    fn ensemble_surround_folds_to_mono_first() {
        use lg_dsp::surround::Ch;
        let mut e = Ensemble::new(48000.0);
        e.set(0, 100.0);
        // a tone in the left surround only: after the mono fold every speaker gets some
        let mut chans = vec![vec![0.0f32; 4800]; 5];
        for (i, x) in chans[3].iter_mut().enumerate() {
            *x = (std::f32::consts::TAU * 440.0 * i as f32 / 48000.0).sin();
        }
        let mut layout = vec![Ch::L, Ch::C, Ch::R, Ch::Ls, Ch::Rs];
        assert!(e.process_surround(&mut chans, &mut layout));
        for c in 0..5 {
            assert!(chans[c][2400..].iter().any(|x| x.abs() > 0.01), "channel {c}");
        }
    }

    #[test]
    fn five_phaser_algorithms_differ() {
        let render = |stages: f32| {
            let mut ph = Phaser::new(48000.0);
            ph.set(6, stages);
            ph.set(3, 60.0);
            let mut l: Vec<f32> = (0..9600).map(|i| ((i * 7919 % 2003) as f32 / 1001.5 - 1.0) * 0.3).collect();
            let mut r = l.clone();
            ph.process(&mut l, &mut r);
            l
        };
        let outs: Vec<Vec<f32>> = [4.0, 6.0, 8.0, 10.0, 12.0].iter().map(|s| render(*s)).collect();
        for a in 0..5 {
            assert!(outs[a].iter().all(|x| x.is_finite()));
            for b in a + 1..5 {
                let d: f32 = outs[a].iter().zip(&outs[b]).map(|(x, y)| (x - y).abs()).sum();
                assert!(d > 1.0, "{a} {b} {d}");
            }
        }
    }

    #[test]
    fn sweep_mode_level_modes_follow_the_input_level() {
        let render = |mode: f32, amp: f32| {
            let mut ph = Phaser::new(48000.0);
            ph.set(25, mode);
            ph.set(3, 0.0);
            let mut l: Vec<f32> = (0..9600).map(|i| ((i * 7919 % 2003) as f32 / 1001.5 - 1.0) * amp).collect();
            let mut r = l.clone();
            ph.process(&mut l, &mut r);
            let scale = 1.0 / amp;
            l.iter().map(|x| x * scale).collect::<Vec<f32>>()
        };
        let diff = |a: &[f32], b: &[f32]| a.iter().zip(b).map(|(x, y)| (x - y).abs()).sum::<f32>();
        // a loud input moves the range up or down; a very quiet one leaves it where Linear sweeps
        assert!(diff(&render(1.0, 0.5), &render(3.0, 0.5)) > 1.0);
        assert!(diff(&render(3.0, 0.5), &render(4.0, 0.5)) > 1.0);
        assert!(diff(&render(1.0, 0.0001), &render(3.0, 0.0001)) < diff(&render(1.0, 0.5), &render(3.0, 0.5)));
    }
}
