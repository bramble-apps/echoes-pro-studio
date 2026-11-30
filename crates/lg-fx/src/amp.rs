//! Guitar and bass amp simulation: Amp Designer and Bass Amp Designer stand-ins (working names
//! "Amp Sculptor" and "Bass Amp Sculptor"), on one modelled amp engine.
//!
//! The chain, as a real amp: input coupling high-pass → two (guitar) or one (bass) preamp
//! triode stages with interstage filtering (asymmetric soft clipping, 4x oversampled) → the
//! model's tone stack (Bass / Mids / Treble: a Fender-style scooped stack, a British TMB stack
//! with forward mids, or a flatter boutique one) → the effects → power amp (Master drives a push-pull stage
//! with supply sag; Presence lifts the highs in its feedback loop) → cabinet (speaker
//! resonance, cone break-up roll-off and the cabinet's size colour) → microphone (its frequency
//! character; position X moves off the cone centre = darker, Z back = less proximity bass and a
//! touch of room) → output. Amp Designer's and Guitar Amp Pro's effects (tremolo / vibrato, spring
//! reverb) sit in the amp before Presence and Master, on the preamplified signal.
//!
//! Each amp head has its own voicing (gain range, stage bias, stack, sag, bright cap), each
//! cabinet its own speaker model. Positions follow the research maps where they are anchored:
//! Amp Designer's knobs 1-6, Speaker 20, FX 24-25, Reverb 30-32 are value-confirmed; the model
//! menus' ORDER is ours (Logic's enumeration order is not decoded yet). Bass Amp Designer's
//! positions are mostly provisional (graphic EQ 32-38 and the two parametric mids 39-44 are the
//! clearest).

use crate::distortion::Over4;
use crate::util::{Biquad, Coefs, Delay, Follower, Phase, Values, db, flush, plugin_impl, sine01};
use lg_dsp::{Param, Unit};

pub const AMPS: &[&str] = &[
    "British Amp", "Tweed Amp", "Black Panel Amp", "Silver Panel Amp", "Brown Panel Amp", "Blues Blaster Amp", "Vintage British Amp", "Modern British Amp", "Brown Amp", "British Blues Amp", "Modern American Amp", "Studio Amp",
    "Boutique British Amp", "Sunshine Amp", "Stadium Amp", "Boutique Retro Amp", "High Octane Amp", "Turbo Amp", "Pawnshop Amp", "Transparent Preamp",
];
pub const EQ_MODELS: &[&str] = &["British Bright", "US Classic", "Boutique", "Custom EQ Model", "Vintage", "Modern"];
pub const SPEAKERS: &[&str] = &[
    "British 1x12", "British 2x12", "Tweed 1x12", "Tweed 4x10", "Tweed 1x10", "Black Panel 4x10", "Silver Panel 2x12", "Black Panel 1x10", "Brown Panel 1x12", "Brown Panel 1x15", "Vintage British 4x12", "Modern British 4x12", "Brown 4x12",
    "British Blues 2x12", "Modern American 4x12", "Studio 1x12", "Boutique British 2x12", "Sunshine 4x12", "Sunshine 1x12", "Stadium 4x12", "Stadium 2x12", "Boutique Retro 2x12", "High Octane 4x12", "Turbo 4x12", "Pawnshop 1x8", "DI Box",
];
/// The Model pop-up: preset amp + cabinet + EQ combinations, in Logic's groups ("## " lines
/// are the group headings). The Transparent Preamp is in the Amp menu only.
pub const MODELS: &[&str] = &[
    "## Tweed Combos", "Small Tweed Combo", "Large Tweed Combo", "Mini Tweed Combo",
    "## Classic American Combos", "Large Black Panel Combo", "Silver Panel Combo", "Mini Black Panel Combo", "Small Brown Panel Combo", "Blues Blaster Combo",
    "## British Stacks", "Vintage British Stack", "Modern British Stack", "Brown Stack",
    "## British Combos", "British Blues Combo", "British Combo", "Small British Combo", "Boutique British Combo",
    "## British Alternatives", "Sunshine Stack", "Small Sunshine Combo", "Stadium Stack", "Stadium Combo",
    "## Metal Stacks", "Modern American Stack", "High Octane Stack", "Turbo Stack",
    "## Additional Combos", "Studio Combo", "Boutique Retro Combo", "Pawnshop Combo",
];

/// A model's amp, EQ model and cabinet (indexes into AMPS, EQ_MODELS, SPEAKERS).
pub fn model_parts(model: &str) -> Option<(usize, usize, usize)> {
    let (amp, eq, cab) = match model {
        "Small Tweed Combo" => ("Tweed Amp", "US Classic", "Tweed 1x12"),
        "Large Tweed Combo" => ("Tweed Amp", "US Classic", "Tweed 4x10"),
        "Mini Tweed Combo" => ("Tweed Amp", "US Classic", "Tweed 1x10"),
        "Large Black Panel Combo" => ("Black Panel Amp", "US Classic", "Black Panel 4x10"),
        "Silver Panel Combo" => ("Silver Panel Amp", "US Classic", "Silver Panel 2x12"),
        "Mini Black Panel Combo" => ("Black Panel Amp", "US Classic", "Black Panel 1x10"),
        "Small Brown Panel Combo" => ("Brown Panel Amp", "US Classic", "Brown Panel 1x12"),
        "Blues Blaster Combo" => ("Blues Blaster Amp", "US Classic", "Brown Panel 1x15"),
        "Vintage British Stack" => ("Vintage British Amp", "Vintage", "Vintage British 4x12"),
        "Modern British Stack" => ("Modern British Amp", "British Bright", "Modern British 4x12"),
        "Brown Stack" => ("Brown Amp", "Vintage", "Brown 4x12"),
        "British Blues Combo" => ("British Blues Amp", "Vintage", "British Blues 2x12"),
        "British Combo" => ("British Amp", "British Bright", "British 2x12"),
        "Small British Combo" => ("British Amp", "British Bright", "British 1x12"),
        "Boutique British Combo" => ("Boutique British Amp", "Boutique", "Boutique British 2x12"),
        "Sunshine Stack" => ("Sunshine Amp", "British Bright", "Sunshine 4x12"),
        "Small Sunshine Combo" => ("Sunshine Amp", "British Bright", "Sunshine 1x12"),
        "Stadium Stack" => ("Stadium Amp", "Vintage", "Stadium 4x12"),
        "Stadium Combo" => ("Stadium Amp", "Vintage", "Stadium 2x12"),
        "Modern American Stack" => ("Modern American Amp", "Modern", "Modern American 4x12"),
        "High Octane Stack" => ("High Octane Amp", "Modern", "High Octane 4x12"),
        "Turbo Stack" => ("Turbo Amp", "Modern", "Turbo 4x12"),
        "Studio Combo" => ("Studio Amp", "US Classic", "Studio 1x12"),
        "Boutique Retro Combo" => ("Boutique Retro Amp", "Boutique", "Boutique Retro 2x12"),
        "Pawnshop Combo" => ("Pawnshop Amp", "US Classic", "Pawnshop 1x8"),
        _ => return None,
    };
    let at = |l: &[&str], n: &str| l.iter().position(|x| *x == n);
    Some((at(AMPS, amp)?, at(EQ_MODELS, eq)?, at(SPEAKERS, cab)?))
}

/// Picking a model also sets Amp (18), EQ Model (19) and Speaker (20).
pub fn amp_links(set: &[(u32, f32)]) -> Vec<(u32, f32)> {
    let mut out = set.to_vec();
    for &(id, v) in set {
        if id == MODEL_ID {
            if let Some((a, e, c)) = MODELS.get(v.round().max(0.0) as usize).and_then(|m| model_parts(m)) {
                out.extend([(18, a as f32), (19, e as f32), (20, c as f32)]);
            }
        }
    }
    out
}

/// (our own id) the Model pop-up.
pub const MODEL_ID: u32 = 1001;

pub const MICS: &[&str] = &["Ribbon 121", "Condenser 414", "Dynamic 57", "Dynamic 609", "Condenser 87", "Dynamic 20", "Dynamic 421"];
const REVERBS: &[&str] = &["Vintage Spring", "Simple Spring", "Mellow Spring", "Bright Spring", "Dark Spring", "Resonant Spring", "Boutique Spring", "Sweet Reverb", "Rich Reverb", "Warm Reverb"];

/// A head's voicing.
#[derive(Clone, Copy)]
pub(crate) struct Voice {
    /// preamp gain range (dB at Gain 10)
    gain_db: f32,
    /// stage asymmetry (0 = symmetric)
    bias: f32,
    /// number of preamp stages driven hard (1 or 2)
    stages: usize,
    /// tone stack: 0 scooped (US), 1 mid-forward (British), 2 flat (boutique)
    stack: usize,
    /// power-supply sag (0..1) and power stage hardness
    sag: f32,
    hard: f32,
    /// bright cap: treble added at low Gain settings (dB)
    bright: f32,
}

pub(crate) const VOICES: [Voice; 20] = [
    Voice { gain_db: 34.0, bias: 0.25, stages: 2, stack: 1, sag: 0.3, hard: 0.5, bright: 3.0 },
    Voice { gain_db: 30.0, bias: 0.35, stages: 1, stack: 0, sag: 0.6, hard: 0.3, bright: 2.0 },
    Voice { gain_db: 24.0, bias: 0.15, stages: 1, stack: 0, sag: 0.25, hard: 0.4, bright: 4.0 },
    Voice { gain_db: 26.0, bias: 0.18, stages: 1, stack: 0, sag: 0.3, hard: 0.4, bright: 3.5 },
    Voice { gain_db: 30.0, bias: 0.25, stages: 1, stack: 0, sag: 0.45, hard: 0.35, bright: 2.5 },
    Voice { gain_db: 34.0, bias: 0.3, stages: 2, stack: 0, sag: 0.4, hard: 0.45, bright: 2.0 },
    Voice { gain_db: 36.0, bias: 0.25, stages: 2, stack: 1, sag: 0.35, hard: 0.55, bright: 3.0 },
    Voice { gain_db: 46.0, bias: 0.15, stages: 2, stack: 1, sag: 0.2, hard: 0.7, bright: 1.5 },
    Voice { gain_db: 42.0, bias: 0.2, stages: 2, stack: 1, sag: 0.3, hard: 0.6, bright: 1.5 },
    Voice { gain_db: 32.0, bias: 0.3, stages: 2, stack: 1, sag: 0.45, hard: 0.4, bright: 2.0 },
    Voice { gain_db: 50.0, bias: 0.12, stages: 2, stack: 0, sag: 0.15, hard: 0.8, bright: 1.0 },
    Voice { gain_db: 38.0, bias: 0.2, stages: 2, stack: 2, sag: 0.25, hard: 0.5, bright: 2.0 },
    Voice { gain_db: 36.0, bias: 0.28, stages: 2, stack: 2, sag: 0.4, hard: 0.45, bright: 3.0 },
    Voice { gain_db: 40.0, bias: 0.22, stages: 2, stack: 1, sag: 0.3, hard: 0.6, bright: 2.0 },
    Voice { gain_db: 48.0, bias: 0.15, stages: 2, stack: 1, sag: 0.2, hard: 0.75, bright: 1.0 },
    Voice { gain_db: 34.0, bias: 0.3, stages: 2, stack: 2, sag: 0.45, hard: 0.4, bright: 2.5 },
    Voice { gain_db: 52.0, bias: 0.1, stages: 2, stack: 1, sag: 0.15, hard: 0.85, bright: 0.5 },
    Voice { gain_db: 54.0, bias: 0.1, stages: 2, stack: 0, sag: 0.1, hard: 0.9, bright: 0.5 },
    Voice { gain_db: 28.0, bias: 0.4, stages: 1, stack: 2, sag: 0.7, hard: 0.3, bright: 1.0 },
    Voice { gain_db: 18.0, bias: 0.05, stages: 1, stack: 2, sag: 0.0, hard: 0.1, bright: 0.0 },
];

/// A cabinet: low resonance (Hz, Q), roll-off corner (Hz), a mid colour (Hz, dB).
#[derive(Clone, Copy)]
pub(crate) struct Cab {
    pub(crate) res: f32,
    pub(crate) res_q: f32,
    pub(crate) top: f32,
    pub(crate) colour: f32,
    pub(crate) colour_db: f32,
}

pub(crate) fn cab_for(name: &str) -> Cab {
    let n = name;
    let (res, top) = if n.contains("4x12") {
        (95.0, 5000.0)
    } else if n.contains("2x12") {
        (105.0, 5400.0)
    } else if n.contains("4x10") {
        (120.0, 6000.0)
    } else if n.contains("1x15") {
        (75.0, 4200.0)
    } else if n.contains("1x10") || n.contains("1x8") {
        (150.0, 5600.0)
    } else if n.contains("DI") {
        (30.0, 12000.0)
    } else {
        (115.0, 5600.0)
    };
    let (colour, colour_db) = if n.starts_with("British") || n.starts_with("Vintage British") {
        (2400.0, 3.0)
    } else if n.starts_with("Tweed") || n.starts_with("Brown Panel") {
        (1200.0, 2.0)
    } else if n.contains("Black Panel") || n.contains("Silver") {
        (3000.0, 2.0)
    } else if n.contains("Modern") || n.contains("High Octane") || n.contains("Turbo") || n.contains("Stadium") {
        (2000.0, -2.5)
    } else {
        (1800.0, 1.5)
    };
    Cab { res, res_q: if n.contains("DI") { 0.5 } else { 1.6 }, top, colour, colour_db }
}

/// The modelled amp (guitar or bass voicing), stereo-linked (one model per channel).
pub(crate) struct AmpCore {
    rate: f32,
    os: [[Over4; 3]; 2],
    inter: [[Biquad; 2]; 2],
    input_hp: [Biquad; 2],
    stack: [[Biquad; 4]; 2],
    presence: [Biquad; 2],
    cab: [[Biquad; 5]; 2],
    mic: [[Biquad; 3]; 2],
    pub(crate) sag: Follower,
    pub(crate) pre_gain: f32,
    master: f32,
    voice: Voice,
    dc: [[f32; 3]; 2],
    dck: f32,
    /// The tone stack (bass / mids / treble) runs outside, ahead of the pre-amp's compressor
    /// and additional EQ (Bass Amp Designer); only the input high-pass stays here.
    ext_stack: bool,
}

impl AmpCore {
    pub(crate) fn new(rate: f32) -> AmpCore {
        AmpCore {
            rate,
            os: [[Over4::new(rate); 3]; 2],
            inter: [[Biquad::default(); 2]; 2],
            input_hp: [Biquad::default(); 2],
            stack: [[Biquad::default(); 4]; 2],
            presence: [Biquad::default(); 2],
            cab: [[Biquad::default(); 5]; 2],
            mic: [[Biquad::default(); 3]; 2],
            sag: Follower::new(rate, 15.0, 250.0),
            pre_gain: 1.0,
            master: 1.0,
            voice: VOICES[0],
            dc: [[0.0; 3]; 2],
            dck: 1.0 - (-crate::util::TAU * 12.0 / rate).exp(),
            ext_stack: false,
        }
    }

    /// Takes the tone stack out of the amp chain; `run_tone` then runs it (Bass Amp Designer).
    pub(crate) fn set_ext_stack(&mut self, tone: [Coefs; 3]) {
        self.ext_stack = true;
        for s in 0..2 {
            for i in 0..3 {
                self.stack[s][i].c = tone[i];
            }
        }
    }

    /// One sample through the tone stack alone.
    #[inline]
    pub(crate) fn run_tone(&mut self, s: usize, x: f32) -> f32 {
        let mut y = x;
        for b in self.stack[s][..3].iter_mut() {
            y = b.run(y);
        }
        y
    }

    /// Sets the amp. Knobs are 0..10.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn set(&mut self, voice: Voice, gain: f32, bass: f32, mids: f32, treble: f32, presence: f32, master: f32, stack: usize, cab: Cab, mic: usize, mic_x: f32, mic_z: f32, low_hp: f32) {
        let r = self.rate;
        self.voice = voice;
        self.pre_gain = db(gain / 10.0 * voice.gain_db - 6.0);
        self.master = db((master / 10.0) * 24.0 - 12.0);
        let bright = voice.bright * (1.0 - gain / 10.0);
        let b = (bass - 5.0) / 5.0;
        let m = (mids - 5.0) / 5.0;
        let t = (treble - 5.0) / 5.0;
        // the stacks: passive stacks lose level and interact; approximated with shelves/peaks
        let (mid_f, mid_base, bass_f, treb_f) = match stack {
            0 => (500.0, -6.0, 120.0, 2500.0),
            1 => (700.0, -1.5, 150.0, 2800.0),
            // Vintage (Tweed / old British stack): hardly any insertion loss, so it drives
            // the power stage harder (loud, quick to distort), softer highs than British Bright
            3 => (650.0, 0.0, 130.0, 2200.0),
            // Modern: a deep mid scoop for rock and metal
            4 => (650.0, -9.0, 90.0, 4000.0),
            _ => (800.0, -3.0, 110.0, 3200.0),
        };
        if stack == 3 {
            self.pre_gain *= db(4.0);
        }
        let stack_c = [
            Coefs::low_shelf(r, bass_f, 0.7, b * 10.0),
            Coefs::peak(r, mid_f, 0.8, mid_base * (1.0 - (mids / 10.0)) + m * 6.0),
            Coefs::high_shelf(r, treb_f, 0.7, t * 10.0 + bright),
            Coefs::highpass(r, low_hp, 0.6),
        ];
        let pres = Coefs::high_shelf(r, 3500.0, 0.8, presence / 10.0 * 8.0 - 2.0);
        let mut cab_c = [
            Coefs::highpass(r, cab.res * 0.8, 0.6),
            Coefs::peak(r, cab.res, cab.res_q, 4.0),
            Coefs::lowpass(r, cab.top.min(r * 0.45), 0.9),
            Coefs::lowpass(r, (cab.top * 1.3).min(r * 0.45), 0.6),
            Coefs::peak(r, cab.colour, 1.0, cab.colour_db),
        ];
        if cab.res < 40.0 {
            cab_c[1] = Coefs::THRU;
        }
        // microphones: (presence peak Hz, dB, top roll-off Hz); X off-axis darkens, Z adds space
        let (pk, pk_db, top) = match mic {
            0 => (1200.0, 1.5, 7000.0),
            1 => (6000.0, 2.0, 16000.0),
            2 => (4500.0, 4.0, 11000.0),
            // Condenser 87: smooth, extended top
            4 => (5000.0, 1.5, 18000.0),
            // Dynamic 20: flat, broadcast-style, rolled-off top
            5 => (2000.0, 1.0, 9000.0),
            // Dynamic 421: forward upper mids
            6 => (3500.0, 3.5, 13000.0),
            _ => (2500.0, 3.0, 12000.0),
        };
        // X: from the cone centre (on-axis) towards the rim: brighter and thinner; Z: closer
        // to the speaker = more bass (proximity)
        let off = mic_x.clamp(0.0, 1.0);
        let mic_c = [
            // the presence peak moves up and grows towards the rim
            Coefs::peak(r, (pk + (4000.0 - pk) * off).min(r * 0.4), 1.0, pk_db + 5.0 * off),
            Coefs::lowpass(r, (top * (1.0 + 0.3 * off)).min(r * 0.45), 0.707),
            Coefs::low_shelf(r, 200.0, 0.7, 3.0 * (1.0 - mic_z.clamp(0.0, 1.0)) - 1.5 - 3.0 * off),
        ];
        for s in 0..2 {
            for i in 0..4 {
                self.stack[s][i].c = stack_c[i];
            }
            self.presence[s].c = pres;
            for i in 0..5 {
                self.cab[s][i].c = cab_c[i];
            }
            for i in 0..3 {
                self.mic[s][i].c = mic_c[i];
            }
            self.input_hp[s].c = Coefs::highpass(r, 70.0, 0.6);
            self.inter[s][0].c = Coefs::lowpass(r, 9000.0, 0.6);
            self.inter[s][1].c = Coefs::highpass(r, 120.0, 0.6);
        }
    }

    pub(crate) fn clear(&mut self) {
        for s in 0..2 {
            for o in self.os[s].iter_mut() {
                o.clear();
            }
            for b in self.inter[s].iter_mut().chain(self.stack[s].iter_mut()).chain(self.cab[s].iter_mut()).chain(self.mic[s].iter_mut()) {
                b.clear();
            }
            self.input_hp[s].clear();
            self.presence[s].clear();
        }
        self.dc = [[0.0; 3]; 2];
        self.sag.env = 0.0;
    }

    /// One sample through the stages up to `stage`: 0 the pre-amp only (Direct PreAmp Out),
    /// 1 plus the power amp (Direct PowerAmp Out, a DI Box cabinet), 2 plus cabinet and mic.
    #[inline]
    pub(crate) fn run_to(&mut self, s: usize, x: f32, sag_amt: f32, stage: u8) -> f32 {
        self.run_fx(s, x, sag_amt, stage, |y| y)
    }

    /// Like `run_to`, with the amp's effects section (`fx`) in its place in the signal flow: it
    /// receives the pre-amp signal after the tone stack, before Presence and Master (the power amp).
    #[inline]
    pub(crate) fn run_fx(&mut self, s: usize, x: f32, sag_amt: f32, stage: u8, mut fx: impl FnMut(f32) -> f32) -> f32 {
        let v = self.voice;
        let bias = v.bias;
        // (the bias's own share, the same every sample)
        let rest = bias / (1.0 + bias * 1.3).powf(0.77);
        let tri = |u: f32| -> f32 {
            // triode: asymmetric soft clip (positive side squashes sooner)
            let u = u + bias;
            let y = if u > 0.0 { u / (1.0 + u * 1.3).powf(0.77) } else { (u * 0.8).tanh() / 0.8 };
            y - rest
        };
        let mut y = self.input_hp[s].run(x) * self.pre_gain;
        y = self.os[s][0].run(y, tri);
        if v.stages > 1 {
            let i0 = self.inter[s][0].run(y);
            y = self.inter[s][1].run(i0) * 6.0;
            y = self.os[s][1].run(y, tri);
        }
        self.dc[s][0] = flush(self.dc[s][0] + self.dck * (y - self.dc[s][0]));
        y -= self.dc[s][0];
        let n = if self.ext_stack { 3 } else { 0 };
        for b in self.stack[s][n..].iter_mut() {
            y = b.run(y);
        }
        y = fx(y);
        if stage == 0 {
            // pre-amp out: Master is the pre-amp's master gain
            return y * self.master * 0.5;
        }
        // power amp: push-pull (symmetric), harder as Master rises, softened by sag
        let drive = self.master * (1.0 - v.sag * sag_amt * 0.5);
        let hard = v.hard;
        y = self.presence[s].run(y);
        y = self.os[s][2].run(y * drive, |u| {
            let soft = u.tanh();
            // u / (1 + u⁴)^¼, the powers as products and square roots (no powf calls)
            let u2 = u * u;
            let firm = u / (1.0 + u2 * u2).sqrt().sqrt();
            soft * (1.0 - hard) + firm * hard
        }) / drive.max(0.3).sqrt();
        if stage >= 2 {
            for b in self.cab[s].iter_mut() {
                y = b.run(y);
            }
            for b in self.mic[s].iter_mut() {
                y = b.run(y);
            }
        }
        y
    }
}

/// A short spring reverb: a dispersive all-pass chain (the chirp) in a damped feedback loop.
/// Each Reverb type is its own voicing (see `SpringVoice`): the springs (Vintage, Simple,
/// Mellow, Bright, Dark, Resonant, Boutique) differ in brightness, splash (the all-pass
/// dispersion), tail length, bass and mid colour; Mellow is low-fidelity (a held,
/// down-sampled return); Resonant drives a mid peak into soft clipping. The three modern
/// reverbs (Sweet, Rich, Warm) use longer, denser loops with little chirp.
pub(crate) struct Spring {
    ap: [[(Delay, f32); 4]; 2],
    loop_d: [Delay; 2],
    lp: [crate::util::OnePole; 2],
    hp: [crate::util::OnePole; 2],
    tone: [Biquad; 2],
    shelf: [Biquad; 2],
    hold: [(f32, u32); 2],
    fb: f32,
    v: SpringVoice,
}

/// A Reverb type's voicing.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct SpringVoice {
    /// Loop low-pass (brightness), Hz.
    pub cut: f32,
    /// Loop feedback (tail length).
    pub fb: f32,
    /// All-pass coefficient: higher = more dispersion, a splashier chirp.
    pub splash: f32,
    /// Input high-pass (thinner lows), Hz.
    pub low_cut: f32,
    /// Low shelf at 200 Hz, dB (richer bass).
    pub bass_db: f32,
    /// A mid peak at 1.2 kHz, dB (Resonant: strong mids, driven).
    pub mid_db: f32,
    /// Soft-clip drive of the return (0 = clean).
    pub drive: f32,
    /// Sample-and-hold factor of the return (1 = full fidelity).
    pub lofi: u32,
    /// Loop length scale (modern reverbs: longer, denser).
    pub size: f32,
    /// Output level trim.
    pub level: f32,
}

impl SpringVoice {
    pub(crate) fn of(kind: usize) -> SpringVoice {
        let v = |cut, fb, splash, low_cut, bass_db, mid_db, drive, lofi, size, level| SpringVoice { cut, fb, splash, low_cut, bass_db, mid_db, drive, lofi, size, level };
        match kind {
            // Simple: darker and subtler than Vintage
            1 => v(3200.0, 0.70, 0.55, 120.0, 0.0, 0.0, 0.0, 1, 1.0, 0.75),
            // Mellow: darker still, low-fidelity
            2 => v(2200.0, 0.72, 0.5, 150.0, 0.0, 0.0, 0.0, 3, 1.0, 0.8),
            // Bright: brilliant, less splash than Vintage
            3 => v(8500.0, 0.74, 0.45, 220.0, -1.5, 0.0, 0.0, 1, 1.0, 0.9),
            // Dark: moody, more restrained than Mellow (darker, shorter, full fidelity)
            4 => v(1700.0, 0.66, 0.45, 120.0, 1.0, 0.0, 0.0, 1, 1.0, 0.7),
            // Resonant: a strong, slightly distorted midrange
            5 => v(4500.0, 0.80, 0.6, 180.0, 0.0, 9.0, 2.5, 1, 1.0, 0.8),
            // Boutique: a modern Vintage with richer bass and mids
            6 => v(6000.0, 0.78, 0.72, 90.0, 4.0, 2.5, 0.0, 1, 1.0, 0.9),
            // Sweet: smooth, modern, rich lows
            7 => v(5000.0, 0.84, 0.3, 60.0, 4.0, 0.0, 0.0, 1, 1.6, 0.85),
            // Rich: balanced modern
            8 => v(6500.0, 0.84, 0.3, 90.0, 0.0, 0.0, 0.0, 1, 1.6, 0.85),
            // Warm: lush modern, understated highs
            9 => v(3000.0, 0.87, 0.3, 80.0, 2.0, 0.0, 0.0, 1, 1.8, 0.85),
            // Vintage: bright and splashy
            _ => v(6000.0, 0.78, 0.72, 200.0, 0.0, 0.0, 0.0, 1, 1.0, 1.0),
        }
    }
}

impl Spring {
    pub(crate) fn new(rate: f32) -> Spring {
        let mk = |ms: f32| (Delay::new((ms * 0.001 * rate) as usize + 4), ms * 0.001 * rate);
        let mut s = Spring {
            ap: [[mk(2.1), mk(3.7), mk(5.3), mk(7.9)], [mk(2.3), mk(3.9), mk(5.9), mk(8.3)]],
            loop_d: [Delay::new((0.12 * rate) as usize), Delay::new((0.12 * rate) as usize)],
            lp: [crate::util::OnePole::new(rate, 4500.0); 2],
            hp: [crate::util::OnePole::new(rate, 150.0); 2],
            tone: [Biquad::new(Coefs::default()), Biquad::new(Coefs::default())],
            shelf: [Biquad::new(Coefs::default()), Biquad::new(Coefs::default())],
            hold: [(0.0, 0); 2],
            fb: 0.75,
            v: SpringVoice::of(0),
        };
        s.set(rate, 0);
        s
    }
    pub(crate) fn set(&mut self, rate: f32, kind: usize) {
        let v = SpringVoice::of(kind);
        self.v = v;
        self.fb = v.fb;
        for k in 0..2 {
            self.lp[k].set(rate, v.cut);
            self.hp[k].set(rate, v.low_cut);
            self.tone[k] = Biquad::new(Coefs::peak(rate, 1200.0, 1.4, v.mid_db));
            self.shelf[k] = Biquad::new(Coefs::low_shelf(rate, 200.0, 0.7, v.bass_db));
        }
    }
    pub(crate) fn clear(&mut self) {
        for c in self.ap.iter_mut() {
            for (d, _) in c.iter_mut() {
                d.clear();
            }
        }
        for d in self.loop_d.iter_mut() {
            d.clear();
        }
        for k in 0..2 {
            self.tone[k].clear();
            self.shelf[k].clear();
            self.hold[k] = (0.0, 0);
        }
    }
    #[inline]
    pub(crate) fn run(&mut self, s: usize, x: f32, rate: f32) -> f32 {
        let v = self.v;
        let x = self.hp[s].hp(x);
        let l = self.loop_d[s].read(0.033 * v.size * rate * if s == 1 { 1.13 } else { 1.0 });
        let mut y = x + l * self.fb;
        let g = v.splash;
        for (d, len) in self.ap[s].iter_mut() {
            let z = d.read(*len * v.size.sqrt());
            let w = y + g * z;
            d.push(w);
            y = z - g * w;
        }
        // low fidelity: the tail held at a fraction of the rate (then smoothed by the low-pass)
        if v.lofi > 1 {
            let (h, n) = &mut self.hold[s];
            if *n == 0 {
                *h = y;
            }
            *n = (*n + 1) % v.lofi;
            y = *h;
        }
        let y = flush(self.lp[s].lp(y));
        self.loop_d[s].push(y);
        // the return's colour: bass shelf, mid peak (driven for Resonant)
        let mut o = self.shelf[s].run(self.tone[s].run(y));
        if v.drive > 0.0 {
            o = (o * v.drive).tanh() / v.drive.tanh();
        }
        o * v.level
    }
}

// ---------------------------------------------------------------------------------------------
// Amp Designer

static AMP_PARAMS: std::sync::LazyLock<Vec<Param>> = std::sync::LazyLock::new(|| {
    vec![
        Param::new(1, "Gain", 0.0, 10.0, 4.5, Unit::None),
        Param::new(2, "Bass", 0.0, 10.0, 6.7, Unit::None),
        Param::new(3, "Mids", 0.0, 10.0, 3.1, Unit::None),
        Param::new(4, "Treble", 0.0, 10.0, 7.4, Unit::None),
        Param::new(5, "Presence", 0.0, 10.0, 8.3, Unit::None),
        Param::new(6, "Master", 0.0, 10.0, 9.4, Unit::None),
        Param::new(7, "Output Level", -40.0, 12.0, -7.0, Unit::Db),
        Param::new(9, "FX Speed", 0.0, 10.0, 5.0, Unit::None),
        Param::menu(18, "Amp", AMPS, 0.0),
        Param::menu(19, "EQ Model", EQ_MODELS, 0.0),
        Param::menu(20, "Speaker", SPEAKERS, 1.0),
        Param::menu(21, "Microphone Type", MICS, 0.0),
        // (Logic's block, R9 map: FX Enable 23, FX Type 24; the mic pad's X and Z are the
        // two floats its drag moves, 14 and 16)
        Param::new(14, "Mic Position X", 0.0, 1.0, 0.0, Unit::None),
        Param::new(16, "Mic Position Z", 0.0, 1.0, 0.0, Unit::None),
        Param::new(23, "FX Enable", 0.0, 1.0, 0.0, Unit::OnOff),
        Param::new(25, "FX Depth", 0.0, 10.0, 7.7, Unit::None),
        Param::menu(24, "FX Type", &["Tremolo", "Vibrato"], 0.0),
        Param::new(30, "Reverb Enable", 0.0, 1.0, 1.0, Unit::OnOff),
        Param::menu(31, "Reverb Type", REVERBS, 8.0),
        Param::new(32, "Reverb Level", 0.0, 10.0, 2.2, Unit::None),
        // (our own id) the Sync/Free switch: synced, Speed steps through note values from four
        // bars to 1/64 (straight, triplet, dotted) at the project tempo
        Param::new(1000, "FX Sync", 0.0, 1.0, 0.0, Unit::OnOff),
        // (our own id) the Model pop-up: British Combo, as the default Amp and Speaker
        Param::menu(MODEL_ID, "Model", MODELS, 16.0),
    ]
});

/// Amp Designer's modulation speed: free (Hz from the Speed knob) or synced to a note value.
fn amp_fx_hz(knob: f32, sync: bool, bpm: f64) -> f32 {
    if sync {
        let idx = 26.0 - (knob.clamp(0.0, 10.0) / 10.0 * 24.0).round();
        crate::util::beats_hz(crate::util::sync_index_beats(-idx), bpm)
    } else {
        0.5 + knob * 0.9
    }
}

pub struct AmpDesigner {
    p: Values,
    rate: f32,
    core: AmpCore,
    spring: Spring,
    fx_ph: Phase,
    vib: [Delay; 2],
    out: f32,
    bpm: f64,
}

impl AmpDesigner {
    pub fn new(rate: f32) -> AmpDesigner {
        let mut a = AmpDesigner { p: Values::new(&AMP_PARAMS), rate, core: AmpCore::new(rate), spring: Spring::new(rate), fx_ph: Phase::default(), vib: [Delay::new((0.02 * rate) as usize), Delay::new((0.02 * rate) as usize)], out: 1.0, bpm: 120.0 };
        a.update();
        a
    }
    fn update(&mut self) {
        let p = &self.p;
        let voice = VOICES[p.idx(18).min(VOICES.len() - 1)];
        let stack = match p.idx(19) {
            0 => 1,
            1 => 0,
            2 => 2,
            4 => 3,
            5 => 4,
            _ => voice.stack,
        };
        let cab = cab_for(SPEAKERS[p.idx(20).min(SPEAKERS.len() - 1)]);
        self.core.set(voice, p.get(1), p.get(2), p.get(3), p.get(4), p.get(5), p.get(6), stack, cab, p.idx(21), p.get(14), p.get(16), 70.0);
        self.spring.set(self.rate, p.idx(31));
        // the models are hot; Output Level -7 dB (the default) brings a typical amp near unity
        self.out = db(p.get(7) - 10.0);
    }
    fn clear(&mut self) {
        self.core.clear();
        self.spring.clear();
        for d in self.vib.iter_mut() {
            d.clear();
        }
    }
    fn tail_secs(&self) -> f32 {
        if self.p.on(30) { 2.0 } else { 0.1 }
    }
}

impl lg_dsp::Effect for AmpDesigner {
    fn process(&mut self, left: &mut [f32], right: &mut [f32]) {
        let rate = self.rate;
        let fx = self.p.on(23);
        let depth = self.p.get(25) / 10.0;
        let speed = amp_fx_hz(self.p.get(9), self.p.on(1000), self.bpm);
        let vibrato = self.p.idx(24) == 1;
        let rev = if self.p.on(30) { self.p.get(32) / 10.0 } else { 0.0 };
        // the DI Box cabinet bypasses the speaker and mic emulation
        let di_box = SPEAKERS.get(self.p.idx(20)) == Some(&"DI Box");
        for i in 0..left.len().min(right.len()) {
            // a guitar amp is mono: both sides through the same model, kept separate for
            // stereo sources
            let lvl = left[i].abs().max(right[i].abs()) * self.core.pre_gain;
            let sag = self.core.sag.run(lvl.min(4.0)) / 4.0;
            let ph = if fx { self.fx_ph.step(rate, speed) } else { 0.0 };
            for (s, x) in [&mut left[i], &mut right[i]].into_iter().enumerate() {
                // the effects sit before Presence and Master, on the preamplified signal
                let (vib, spring) = (&mut self.vib[s], &mut self.spring);
                let y = self.core.run_fx(s, *x, sag, if di_box { 1 } else { 2 }, |mut y| {
                    if fx {
                        if vibrato {
                            vib.push(y);
                            y = vib.read_lin((0.004 + 0.003 * depth * sine01(ph)) * rate);
                        } else {
                            y *= 1.0 - depth * (0.5 + 0.5 * sine01(ph));
                        }
                    }
                    if rev > 0.0 {
                        y += spring.run(s, y, rate) * rev * 0.8;
                    }
                    y
                });
                *x = y * self.out;
            }
        }
    }

    fn set_tempo(&mut self, bpm: f64) {
        if bpm > 0.0 {
            self.bpm = bpm;
        }
    }
}

plugin_impl!(AmpDesigner);

// ---------------------------------------------------------------------------------------------
// Bass Amp Designer

const BASS_AMPS: &[&str] = &["Modern Amp", "Classic Amp", "Flip-Top Amp", "Direct Box", "Customized"];
const BASS_CABS: &[&str] = &["Modern 15\"", "Modern 10\"", "Modern 6\"", "Modern Distant", "Classic 8x10\"", "Flip Top 1x15\"", "Direct (PowerAmp Out)", "Direct (PreAmp Out)", "Modern 3 Way"];
const BASS_MICS: &[&str] = &["Condenser 87", "Dynamic 20", "Dynamic 421"];
const GEQ_BASS: [f32; 7] = [40.0, 100.0, 250.0, 625.0, 1560.0, 3900.0, 6600.0];
const GEQ_BASS_NAMES: [&str; 7] = ["40 Hz", "100 Hz", "250 Hz", "625 Hz", "1560 Hz", "3900 Hz", "6600 Hz"];

static BASS_PARAMS: std::sync::LazyLock<Vec<Param>> = std::sync::LazyLock::new(|| {
    let mut v = vec![
        Param::new(24, "Compressor", 0.0, 1.0, 1.0, Unit::OnOff),
        Param::new(11, "EQ", 0.0, 1.0, 1.0, Unit::OnOff),
        Param::new(6, "Compressor Threshold", -40.0, 0.0, -18.0, Unit::Db),
        Param::new(10, "Gain", 0.0, 10.0, 3.2, Unit::None),
        Param::new(12, "Bass", 0.0, 10.0, 3.4, Unit::None),
        Param::new(14, "Mids", 0.0, 10.0, 6.7, Unit::None),
        Param::new(16, "Treble", 0.0, 10.0, 6.7, Unit::None),
        Param::new(20, "Master", 0.0, 10.0, 4.5, Unit::None),
    ];
    for i in 0..7 {
        v.push(Param::new(32 + i as u32, GEQ_BASS_NAMES[i], -15.0, 15.0, [5.6, 3.6, 0.4, 3.0, 5.2, 5.6, 6.2][i], Unit::Db));
    }
    v.extend([
        Param::new(39, "LMF Gain", -15.0, 15.0, 2.1, Unit::Db),
        Param::new(40, "LMF Freq", 100.0, 2000.0, 742.49, Unit::Hz),
        Param::new(41, "LMF Q", 0.1, 10.0, 1.2875, Unit::Ratio),
        Param::new(42, "HMF Gain", -15.0, 15.0, 1.6, Unit::Db),
        Param::new(43, "HMF Freq", 500.0, 8000.0, 2576.89, Unit::Hz),
        Param::new(44, "HMF Q", 0.1, 10.0, 1.0183, Unit::Ratio),
        Param::menu(29, "Graph/Par EQ", &["Parametric", "Graphic"], 1.0),
        Param::menu(46, "Amp", BASS_AMPS, 1.0),
        Param::menu(47, "Speaker", BASS_CABS, 1.0),
        Param::menu(48, "Microphone Type", BASS_MICS, 0.0),
        Param::new(63, "Amp/DI Mix", 0.0, 100.0, 0.0, Unit::Percent),
        Param::new(64, "Output Gain", -40.0, 12.0, 4.5, Unit::Db),
        // (Logic's 66: kept and written back; Studio's D.I. has no latency to compensate)
        Param::new(66, "DI Delay Compensation", 0.0, 1.0, 0.0, Unit::OnOff),
        // (our own id) where the additional EQ sits: before (default) or after the compressor
        Param::menu(1000, "EQ Position", &["Pre", "Post"], 0.0),
        // (our own ids) the compressor's Hard / Soft algorithm and its Gain relative to the
        // always-on AutoGain
        Param::menu(1001, "Compressor Mode", &["Hard", "Soft"], 1.0),
        Param::new(1002, "Compressor Gain", -12.0, 12.0, 0.0, Unit::Db),
        // (our own ids) channel 2, the D.I. box: Boost (input gain), HF Cut (noise filter) and
        // Tone (six preset curves, with its on/off button)
        Param::new(1, "D.I. Boost", -30.0, 30.0, 0.0, Unit::Db),
        Param::new(2, "D.I. HF Cut", 0.0, 1.0, 0.0, Unit::OnOff),
        Param::new(3, "D.I. Tone On", 0.0, 1.0, 0.0, Unit::OnOff),
        Param::menu(1006, "D.I. Tone", &["1", "2", "3", "4", "5", "6"], 0.0),
        // (our own ids) the amp's Channel switch (I active 0 dB, II passive -15 dB) and Bright
        Param::menu(1007, "Channel", &["I", "II"], 0.0),
        Param::new(8, "Bright", 0.0, 1.0, 0.0, Unit::OnOff),
        // (our own ids) the mic's position: centre to rim, and distance (0 = closest)
        Param::new(1009, "Mic Position X", 0.0, 1.0, 0.0, Unit::None),
        Param::new(1010, "Mic Position Z", 0.0, 1.0, 0.3, Unit::None),
        // (our own id) the compressor's Comp knob: its intensity (the ratio)
        Param::new(1011, "Comp", 0.0, 10.0, 5.0, Unit::None),
        // (our own ids) the amp's EQ section: its on/off switch (the tone controls; "EQ" above
        // is the additional Graphic / Parametric EQ's switch) and the three voicing switches:
        // Low (2 positions, Bass), 1-2-3 (3 positions, Mids), High (2 positions, Treble)
        Param::new(1012, "Tone EQ", 0.0, 1.0, 1.0, Unit::OnOff),
        Param::menu(1013, "Low", &["1", "2"], 0.0),
        Param::menu(15, "1-2-3", &["1", "2", "3"], 1.0),
        Param::menu(1015, "High", &["1", "2"], 0.0),
        // (our own id) Presence: the power amp's high-frequency lift, at the right end beside Master
        Param::new(1016, "Presence", 0.0, 10.0, 5.0, Unit::None),
    ]);
    v
});

/// The EQ section of the three bass amps: Bass / Mids / Treble knobs, each with a switch that
/// changes what the knob does (Low: shelf corner, 1-2-3: mid frequency, High: shelf corner).
/// Off: the tone controls are bypassed.
#[allow(clippy::too_many_arguments)]
fn bass_tone(r: f32, stack: usize, bass: f32, mids: f32, treble: f32, on: bool, low: usize, mid: usize, high: usize) -> [Coefs; 3] {
    if !on {
        return [Coefs::THRU; 3];
    }
    let (mid_f, mid_base, bass_f, treb_f) = match stack {
        0 => (500.0, -6.0, 120.0, 2500.0),
        1 => (700.0, -1.5, 150.0, 2800.0),
        _ => (800.0, -3.0, 110.0, 3200.0),
    };
    let (b, m, t) = ((bass - 5.0) / 5.0, (mids - 5.0) / 5.0, (treble - 5.0) / 5.0);
    let bf = [bass_f, bass_f * 0.5][low.min(1)];
    let mf: f32 = [mid_f * 0.45, mid_f, mid_f * 2.2][mid.min(2)];
    let tf: f32 = [treb_f, treb_f * 1.8][high.min(1)];
    [Coefs::low_shelf(r, bf, 0.7, b * 10.0), Coefs::peak(r, mf.min(r * 0.4), 0.8, mid_base * (1.0 - mids / 10.0) + m * 6.0), Coefs::high_shelf(r, tf.min(r * 0.45), 0.7, t * 10.0)]
}

pub struct BassAmp {
    p: Values,
    rate: f32,
    core: AmpCore,
    eq: [[Biquad; 7]; 2],
    comp: Follower,
    out: f32,
    /// The D.I. box: HF Cut plus the Tone curve's three sections, per side.
    di: [[Biquad; 4]; 2],
    /// The Bright switch's lift of the highs and upper mids before the pre-amp.
    bright: [Biquad; 2],
}

/// Bass Amp Designer's compressor gain for a detected level `e` (dB): Hard about 8:1, Soft
/// 2.5:1; AutoGain (always on) gives back about half of what it takes from a full-scale
/// signal, and Gain (`trim`, dB) adds or removes gain relative to that.
#[cfg(test)]
fn bass_comp(e: f32, thr: f32, hard: bool, trim: f32) -> f32 {
    bass_comp_k(e, thr, hard, trim, 5.0)
}

/// The compressor's gain with the Comp knob `k` (0..10; 5 = the mode's own ratio): the
/// slope above the threshold scales with it.
fn bass_comp_k(e: f32, thr: f32, hard: bool, trim: f32, k: f32) -> f32 {
    // the mode's ratio (Hard 8:1, Soft 2.5:1) doubled or halved every 2.5 steps of the knob
    let ratio = if hard { 8.0 } else { 2.5 } * 2f32.powf((k - 5.0) / 2.5);
    let slope = 1.0 - 1.0 / ratio.max(1.0);
    db(-((e - thr).max(0.0) * slope) - thr * slope * 0.5 + trim)
}

/// The D.I. box's six Tone curves as up to three filter sections.
fn di_tone(r: f32, tone: usize) -> [Coefs; 3] {
    let t = Coefs::THRU;
    match tone {
        // -6 dB scoop over 100 Hz-10 kHz, deepest near 800 Hz
        0 => [Coefs::peak(r, 800.0, 0.35, -6.0), t, t],
        // a deep (-24 dB) V-shaped notch centred near 800 Hz
        1 => [Coefs::peak(r, 800.0, 0.45, -24.0), t, t],
        // a gentle -3 dB scoop, deepest around 800-1200 Hz
        2 => [Coefs::peak(r, 1000.0, 0.35, -3.0), t, t],
        // -3 dB near 8 kHz, a slight lift from 60 Hz to 1 kHz, +3 dB above 10 kHz
        3 => [Coefs::peak(r, 8000.0f32.min(r * 0.4), 1.2, -3.0), Coefs::peak(r, 250.0, 0.5, 1.5), Coefs::high_shelf(r, 12000.0f32.min(r * 0.45), 0.7, 3.0)],
        // a ramp from -24 dB at 10 Hz up to +3 dB near 900 Hz
        4 => [Coefs::highpass(r, 55.0, 0.6), Coefs::peak(r, 900.0, 0.5, 3.0), t],
        // the same ramp, rolling off about 6 dB between 10 and 20 kHz
        _ => [Coefs::highpass(r, 55.0, 0.6), Coefs::peak(r, 900.0, 0.5, 3.0), Coefs::high_shelf(r, 14000.0f32.min(r * 0.45), 0.7, -6.0)],
    }
}

impl BassAmp {
    pub fn new(rate: f32) -> BassAmp {
        let mut b = BassAmp { p: Values::new(&BASS_PARAMS), rate, core: AmpCore::new(rate), eq: [[Biquad::default(); 7]; 2], comp: Follower::new(rate, 10.0, 200.0), out: 1.0, di: [[Biquad::default(); 4]; 2], bright: [Biquad::default(); 2] };
        b.update();
        b
    }
    fn update(&mut self) {
        let (p, r) = (&self.p, self.rate);
        let amp = p.idx(46);
        // bass voicings: clean headroom, one stage; Flip-Top tube warmth; Direct box: no amp colour
        let mut voice = Voice { gain_db: 26.0, bias: 0.15, stages: 1, stack: 2, sag: 0.25, hard: 0.3, bright: 1.0 };
        match amp {
            1 => voice = Voice { gain_db: 30.0, bias: 0.25, sag: 0.45, stack: 1, ..voice },
            2 => voice = Voice { gain_db: 28.0, bias: 0.35, sag: 0.6, stack: 0, ..voice },
            3 => voice = Voice { gain_db: 12.0, bias: 0.0, sag: 0.0, hard: 0.05, bright: 0.0, ..voice },
            _ => {}
        }
        let cab_name = BASS_CABS[p.idx(47).min(BASS_CABS.len() - 1)];
        // Modern 3 Way (15", 10" and 6" in one cabinet): the mic moves vertically across the
        // three speakers (X: 15" at the bottom, 10", 6" at the top) and sits 20, 30 or 40 cm
        // away (Z in three steps)
        let three = cab_name == "Modern 3 Way";
        let (mic_x, mic_z) = if three { (p.get(1009) * 0.6, (p.get(1010) * 2.0).round() / 2.0) } else { (p.get(1009), p.get(1010)) };
        let cab = if three {
            let k = ((p.get(1009) * 3.0) as usize).min(2);
            [Cab { res: 55.0, res_q: 1.3, top: 3400.0, colour: 800.0, colour_db: 2.0 }, Cab { res: 75.0, res_q: 1.3, top: 5000.0, colour: 1500.0, colour_db: 2.0 }, Cab { res: 110.0, res_q: 1.1, top: 7500.0, colour: 2200.0, colour_db: 2.5 }][k]
        } else if cab_name.starts_with("Direct") {
            Cab { res: 30.0, res_q: 0.5, top: 12000.0, colour: 1000.0, colour_db: 0.0 }
        } else if cab_name.contains("15") {
            Cab { res: 60.0, res_q: 1.4, top: 3200.0, colour: 800.0, colour_db: 1.5 }
        } else if cab_name.contains("8x10") {
            Cab { res: 70.0, res_q: 1.3, top: 3800.0, colour: 600.0, colour_db: 2.5 }
        } else if cab_name.contains("6") {
            Cab { res: 120.0, res_q: 1.2, top: 7000.0, colour: 2000.0, colour_db: 2.0 }
        } else {
            Cab { res: 75.0, res_q: 1.4, top: 4500.0, colour: 1500.0, colour_db: 1.5 }
        };
        // Condenser 87, Dynamic 20, Dynamic 421 (the core's mic models 4-6)
        let mic = 4 + p.idx(48).min(2);
        self.core.set(voice, p.get(10), p.get(12), p.get(14), p.get(16), p.get(1016), p.get(20), voice.stack, cab, mic, mic_x, mic_z, 30.0);
        self.core.set_ext_stack(bass_tone(r, voice.stack, p.get(12), p.get(14), p.get(16), p.on(1012), p.idx(1013), p.idx(15), p.idx(1015)));
        for s in 0..2 {
            for i in 0..7 {
                self.eq[s][i].c = if !p.on(11) {
                    Coefs::THRU
                } else if p.idx(29) == 1 {
                    Coefs::peak(r, GEQ_BASS[i].min(r * 0.45), 1.2, p.get(32 + i as u32))
                } else if i == 0 {
                    Coefs::peak(r, p.get(40), p.get(41), p.get(39))
                } else if i == 1 {
                    Coefs::peak(r, p.get(43).min(r * 0.45), p.get(44), p.get(42))
                } else {
                    Coefs::THRU
                };
            }
        }
        self.out = db(p.get(64) - 6.0);
        // Hard: fast and firm; Soft: slow attack, long release (more sustain)
        if p.idx(1001) == 0 {
            self.comp.set(r, 2.0, 120.0);
        } else {
            self.comp.set(r, 30.0, 400.0);
        }
        let br = if p.on(8) { Coefs::high_shelf(r, 1500.0, 0.7, 6.0) } else { Coefs::THRU };
        self.bright[0].c = br;
        self.bright[1].c = br;
        let hf = if p.on(2) { Coefs::lowpass(r, 6000.0f32.min(r * 0.45), 0.707) } else { Coefs::THRU };
        let tone = if p.on(3) { di_tone(r, p.idx(1006)) } else { [Coefs::THRU; 3] };
        for s in 0..2 {
            self.di[s][0].c = hf;
            for k in 0..3 {
                self.di[s][k + 1].c = tone[k];
            }
        }
    }
    fn clear(&mut self) {
        self.core.clear();
        for b in self.eq.iter_mut().flatten() {
            b.clear();
        }
        self.comp.env = 0.0;
    }
    fn tail_secs(&self) -> f32 {
        0.1
    }
}

impl lg_dsp::Effect for BassAmp {
    fn process(&mut self, left: &mut [f32], right: &mut [f32]) {
        let comp_on = self.p.on(24);
        let thr = self.p.get(6);
        let di = self.p.get(63) / 100.0;
        let hard = self.p.idx(1001) == 0;
        let trim = self.p.get(1002);
        let boost = db(self.p.get(1));
        let chan = if self.p.idx(1007) == 1 { db(-15.0) } else { 1.0 };
        let post = self.p.idx(1000) == 1;
        let comp_k = self.p.get(1011);
        // channel 1 follows the Cabinet choice: a speaker runs pre-amp, power amp, cabinet and
        // mic; Direct (PowerAmp Out) pre-amp and power amp; Direct (PreAmp Out) the pre-amp
        let stage = match BASS_CABS.get(self.p.idx(47)) {
            Some(&"Direct (PowerAmp Out)") => 1,
            Some(&"Direct (PreAmp Out)") => 0,
            _ => 2,
        };
        for i in 0..left.len().min(right.len()) {
            // Pre: the EQ shapes what the compressor hears; Post: it shapes the compressed signal
            // the amp's EQ (tone stack) comes first: it feeds the compressor and the additional EQ
            let mut pre = [self.bright[0].run(left[i] * chan), self.bright[1].run(right[i] * chan)];
            pre = [self.core.run_tone(0, pre[0]), self.core.run_tone(1, pre[1])];
            if !post {
                for (s, v) in pre.iter_mut().enumerate() {
                    for b in self.eq[s].iter_mut() {
                        *v = b.run(*v);
                    }
                }
            }
            let lvl = pre[0].abs().max(pre[1].abs());
            let raw = left[i].abs().max(right[i].abs());
            let sag = self.core.sag.run((raw * self.core.pre_gain).min(4.0)) / 4.0;
            // the pre-amp compressor: about 4:1 above its threshold
            let g = if comp_on {
                let e = lg_dsp::gain_to_db(self.comp.run(lvl).max(1e-6));
                bass_comp_k(e, thr, hard, trim, comp_k)
            } else {
                1.0
            };
            for (s, x) in [&mut left[i], &mut right[i]].into_iter().enumerate() {
                let mut v = pre[s] * g;
                if post {
                    for b in self.eq[s].iter_mut() {
                        v = b.run(v);
                    }
                }
                let amp = self.core.run_to(s, v, sag, stage);
                // channel 2: the D.I. box on the dry input
                let mut d = if di > 0.0 { (*x * boost * 1.2).tanh() / 1.2 } else { 0.0 };
                if di > 0.0 {
                    for b in self.di[s].iter_mut() {
                        d = b.run(d);
                    }
                }
                *x = (amp * (1.0 - di) + d * di) * self.out;
            }
        }
    }
}

plugin_impl!(BassAmp);

#[cfg(test)]
mod fx_sync_tests {
    use super::*;
    use lg_dsp::{Effect, Plugin};

    #[test]
    fn bass_di_box_and_compressor_controls() {
        let tone = |f: f32, a: f32| -> Vec<f32> { (0..24000).map(|i| a * (crate::util::TAU * f * i as f32 / 48000.0).sin()).collect() };
        let rms = |v: &[f32]| (v[12000..].iter().map(|x| x * x).sum::<f32>() / 12000.0).sqrt();
        let run = |set: &[(u32, f32)], x: &[f32]| {
            let mut b = BassAmp::new(48000.0);
            for &(id, v) in set {
                b.set(id, v);
            }
            let (mut l, mut r) = (x.to_vec(), x.to_vec());
            b.process(&mut l, &mut r);
            l
        };
        // Blend fully right: the D.I. box alone, clean at a low level
        let x = tone(800.0, 0.05);
        let di = [(63, 100.0), (24, 0.0)];
        let flat = rms(&run(&di, &x));
        // Tone 2 notches 800 Hz deeply, Tone 1 a little, and only with Tone on
        let t2 = rms(&run(&[di[0], di[1], (3, 1.0), (1006, 1.0)], &x));
        let t1 = rms(&run(&[di[0], di[1], (3, 1.0), (1006, 0.0)], &x));
        let off = rms(&run(&[di[0], di[1], (3, 0.0), (1006, 1.0)], &x));
        assert!(lg_dsp::gain_to_db(t2 / flat) < -18.0, "{}", lg_dsp::gain_to_db(t2 / flat));
        let g1 = lg_dsp::gain_to_db(t1 / flat);
        assert!(g1 < -4.0 && g1 > -8.0, "{g1}");
        assert!((off - flat).abs() < 1e-4);
        // Tone 5: -24 dB region at very low frequencies
        let lo = tone(12.0, 0.05);
        let t5 = rms(&run(&[di[0], di[1], (3, 1.0), (1006, 4.0)], &lo)) / rms(&run(&di, &lo));
        assert!(lg_dsp::gain_to_db(t5) < -18.0);
        // Boost raises the input gain; HF Cut takes the highs down
        assert!(rms(&run(&[di[0], di[1], (1, 12.0)], &x)) > 3.0 * flat);
        let hi = tone(12000.0, 0.05);
        assert!(rms(&run(&[di[0], di[1], (2, 1.0)], &hi)) < 0.5 * rms(&run(&di, &hi)));
        // compressor: Hard squeezes more than Soft; AutoGain lifts what sits under the
        // threshold; Gain trims relative to it
        let red = |hard| lg_dsp::gain_to_db(bass_comp(0.0, -30.0, hard, 0.0) / bass_comp(-30.0, -30.0, hard, 0.0));
        assert!(red(true) < -25.0 && red(false) > -20.0, "{} {}", red(true), red(false));
        assert!(lg_dsp::gain_to_db(bass_comp(-40.0, -30.0, true, 0.0)) > 10.0);
        assert!((lg_dsp::gain_to_db(bass_comp(-40.0, -30.0, true, 6.0) / bass_comp(-40.0, -30.0, true, 0.0)) - 6.0).abs() < 1e-3);
        // Soft attacks slower
        let mut h = BassAmp::new(48000.0);
        h.set(1001, 0.0);
        let mut so = BassAmp::new(48000.0);
        so.set(1001, 1.0);
        for _ in 0..240 {
            h.comp.run(1.0);
            so.comp.run(1.0);
        }
        assert!(h.comp.env > so.comp.env + 0.1, "{} {}", h.comp.env, so.comp.env);
    }

    #[test]
    fn reverb_types_have_their_own_voicing() {
        // (brightness: share of the first-difference energy, tail: energy after 0.25 s, low: energy under ~250 Hz)
        let m = |kind: usize| {
            let r = 48000.0;
            let mut sp = Spring::new(r);
            sp.set(r, kind);
            let ir: Vec<f32> = (0..48000).map(|i| sp.run(0, if i == 0 { 1.0 } else { 0.0 }, r)).collect();
            let e: f32 = ir.iter().map(|x| x * x).sum::<f32>().max(1e-12);
            // energy above ~3 kHz (x minus its one-pole low-pass)
            let mut l3 = 0.0f32;
            let d: f32 = ir.iter().map(|x| { l3 += 0.33 * (x - l3); (x - l3).powi(2) }).sum();
            let tail: f32 = ir[12000..].iter().map(|x| x * x).sum();
            let mut lp = 0.0f32;
            let low: f32 = ir.iter().map(|x| { lp += 0.032 * (x - lp); lp * lp }).sum();
            (d / e, tail / e, low / e)
        };
        let v: Vec<(f32, f32, f32)> = (0..10).map(m).collect();
        for k in 0..10 {
            assert!(v[k].0.is_finite() && v[k].1 > 0.0, "{k} {:?}", v[k]);
            for j in 0..k {
                assert!(SpringVoice::of(j) != SpringVoice::of(k));
            }
        }
        let (vin, sim, mel, bri, dar, _res, bou, swe, ric, war) = (v[0], v[1], v[2], v[3], v[4], v[5], v[6], v[7], v[8], v[9]);
        // Vintage brighter than Simple, Simple brighter than Mellow; Bright the most brilliant
        assert!(vin.0 > sim.0 && sim.0 > mel.0, "{vin:?} {sim:?} {mel:?} {dar:?}");
        assert!(bri.0 > vin.0, "{bri:?} {vin:?}");
        // Dark: more restrained (shorter) than Mellow
        assert!(dar.1 < mel.1, "{dar:?} {mel:?}");
        // Boutique: richer bass than Vintage; Sweet richer lows than Rich; Warm fewer highs than Rich
        assert!(bou.2 > vin.2, "{bou:?} {vin:?}");
        assert!(swe.2 > ric.2, "{swe:?} {ric:?}");
        assert!(war.0 < ric.0, "{war:?} {ric:?}");
        // the modern reverbs ring longer than the springs
        assert!(ric.1 > vin.1 && war.1 > sim.1, "{ric:?} {vin:?}");
        // Mellow is the low-fidelity one; Resonant the driven mid peak
        assert!(SpringVoice::of(2).lofi > 1 && (0..10).filter(|k| SpringVoice::of(*k).lofi > 1).count() == 1);
        assert!(SpringVoice::of(5).mid_db > 6.0 && SpringVoice::of(5).drive > 0.0);
    }

    #[test]
    fn bass_cabinet_choice_sets_the_signal_flow() {
        let tone = |f: f32| -> Vec<f32> { (0..24000).map(|i| 0.05 * (crate::util::TAU * f * i as f32 / 48000.0).sin()).collect() };
        let rms = |v: &[f32]| (v[12000..].iter().map(|x| x * x).sum::<f32>() / 12000.0).sqrt();
        let run = |set: &[(u32, f32)], x: &[f32]| {
            let mut b = BassAmp::new(48000.0);
            b.set(24, 0.0);
            b.set(11, 0.0);
            for &(id, v) in set {
                b.set(id, v);
            }
            let (mut l, mut r) = (x.to_vec(), x.to_vec());
            b.process(&mut l, &mut r);
            rms(&l)
        };
        let hi = tone(6000.0);
        // a speaker cabinet (and its mic) takes the highs down; Direct (PowerAmp Out) skips them
        let cab = run(&[(47, 4.0)], &hi);
        let power = run(&[(47, 6.0)], &hi);
        assert!(power > 2.0 * cab, "{power} {cab}");
        // Direct (PreAmp Out) skips the power amp too, and Master is the pre-amp's master gain
        let x = tone(200.0);
        let pre_lo = run(&[(47, 7.0), (20, 2.0)], &x);
        let pre_hi = run(&[(47, 7.0), (20, 8.0)], &x);
        assert!(pre_hi > 3.0 * pre_lo, "{pre_hi} {pre_lo}");
        assert!((run(&[(47, 7.0)], &x) - run(&[(47, 6.0)], &x)).abs() > 1e-4);
        // Modern 3 Way: the mic moving up from the 15" to the 6" speaker brightens it
        let low_mic = run(&[(47, 8.0), (1009, 0.0)], &hi);
        let top_mic = run(&[(47, 8.0), (1009, 1.0)], &hi);
        assert!(top_mic > 1.3 * low_mic, "{top_mic} {low_mic}");
        // ...and sits 20, 30 or 40 cm away: Z in three steps
        assert!((run(&[(47, 8.0), (1010, 0.55)], &x) - run(&[(47, 8.0), (1010, 0.45)], &x)).abs() < 1e-6);
        // the Comp knob sets the intensity
        let red = |k| lg_dsp::gain_to_db(bass_comp_k(0.0, -30.0, true, 0.0, k) / bass_comp_k(-30.0, -30.0, true, 0.0, k));
        assert!(red(9.0) < red(5.0) - 1.0 && red(1.0) > red(5.0) + 5.0, "{} {} {}", red(1.0), red(5.0), red(9.0));
    }

    #[test]
    fn amp_designer_di_box_bypasses_the_speaker() {
        let x: Vec<f32> = (0..24000).map(|i| 0.02 * (crate::util::TAU * 7000.0 * i as f32 / 48000.0).sin()).collect();
        let run = |cab: f32| {
            let mut a = AmpDesigner::new(48000.0);
            a.set(20, cab);
            a.set(30, 0.0);
            let (mut l, mut r) = (x.clone(), x.clone());
            a.process(&mut l, &mut r);
            (l[12000..].iter().map(|v| v * v).sum::<f32>() / 12000.0).sqrt()
        };
        let di = run((SPEAKERS.len() - 1) as f32);
        let cab = run(11.0);
        assert!(di > 2.0 * cab, "{di} {cab}");
    }

    #[test]
    fn bass_channel_and_bright() {
        let tone = |f: f32| -> Vec<f32> { (0..24000).map(|i| 0.01 * (crate::util::TAU * f * i as f32 / 48000.0).sin()).collect() };
        let rms = |v: &[f32]| (v[12000..].iter().map(|x| x * x).sum::<f32>() / 12000.0).sqrt();
        let run = |set: &[(u32, f32)], x: &[f32]| {
            let mut b = BassAmp::new(48000.0);
            b.set(24, 0.0);
            b.set(11, 0.0);
            b.set(47, 6.0); // Direct (PowerAmp Out)
            for &(id, v) in set {
                b.set(id, v);
            }
            let (mut l, mut r) = (x.to_vec(), x.to_vec());
            b.process(&mut l, &mut r);
            rms(&l)
        };
        let x = tone(200.0);
        let g = lg_dsp::gain_to_db(run(&[(1007, 1.0)], &x) / run(&[], &x));
        assert!(g < -8.0, "{g}");
        let h = tone(4000.0);
        assert!(run(&[(8, 1.0)], &h) > 1.4 * run(&[], &h));
        assert!((run(&[(8, 1.0)], &tone(60.0)) / run(&[], &tone(60.0)) - 1.0).abs() < 0.15);
    }

    #[test]
    fn bass_eq_pre_post_matters_only_with_the_compressor() {
        let x: Vec<f32> = (0..24000).map(|i| 0.4 * (crate::util::TAU * 100.0 * i as f32 / 48000.0).sin()).collect();
        let run = |comp: f32, pos: f32| {
            let mut b = BassAmp::new(48000.0);
            b.set(24, comp);
            b.set(33, 15.0); // +15 dB at 100 Hz
            b.set(1000, pos);
            let (mut l, mut r) = (x.clone(), x.clone());
            b.process(&mut l, &mut r);
            l
        };
        assert_eq!(BASS_PARAMS.iter().find(|p| p.id == 1000).unwrap().default, 0.0);
        let d = |a: &[f32], b: &[f32]| a.iter().zip(b).map(|(p, q)| (p - q).abs()).fold(0.0, f32::max);
        assert!(d(&run(0.0, 0.0), &run(0.0, 1.0)) < 1e-4);
        assert!(d(&run(1.0, 0.0), &run(1.0, 1.0)) > 0.01);
    }

    #[test]
    fn bass_eq_section_switches_and_order() {
        let tone = |f: f32| -> Vec<f32> { (0..24000).map(|i| 0.05 * (crate::util::TAU * f * i as f32 / 48000.0).sin()).collect() };
        let lvl = |set: &[(u32, f32)], f: f32| {
            let mut b = BassAmp::new(48000.0);
            b.set(24, 0.0);
            for &(id, v) in set {
                b.set(id, v);
            }
            let (mut l, mut r) = (tone(f), tone(f));
            b.process(&mut l, &mut r);
            (l[12000..].iter().map(|v| v * v).sum::<f32>() / 12000.0).sqrt()
        };
        // the EQ switch bypasses the tone controls
        assert!(lvl(&[(12, 10.0)], 120.0) > lvl(&[(12, 10.0), (1012, 0.0)], 120.0) * 1.3);
        assert!((lvl(&[(12, 10.0), (1012, 0.0)], 120.0) - lvl(&[(12, 0.0), (1012, 0.0)], 120.0)).abs() < 1e-5);
        // each switch changes what its knob does
        assert!((lvl(&[(12, 10.0), (1013, 1.0)], 60.0) - lvl(&[(12, 10.0), (1013, 0.0)], 60.0)).abs() > 1e-3);
        assert!((lvl(&[(14, 10.0), (15, 0.0)], 300.0) - lvl(&[(14, 10.0), (15, 2.0)], 300.0)).abs() > 1e-3);
        assert!((lvl(&[(16, 10.0), (1015, 1.0)], 2500.0) - lvl(&[(16, 10.0), (1015, 0.0)], 2500.0)).abs() > 1e-3);
        let ids = |n: &str| BASS_PARAMS.iter().find(|p| p.name == n).unwrap().choices.len();
        assert_eq!((ids("Low"), ids("1-2-3"), ids("High")), (2, 3, 2));
        // order: the tone stack feeds the compressor (a bass boost drives it harder), and with
        // the additional EQ Pre it sits ahead of the compressor, Post behind it
        let comp = |set: &[(u32, f32)]| {
            let mut b = BassAmp::new(48000.0);
            b.set(24, 1.0);
            b.set(6, -30.0);
            b.set(1002, 0.0);
            for &(id, v) in set {
                b.set(id, v);
            }
            let (mut l, mut r) = (tone(100.0), tone(100.0));
            b.process(&mut l, &mut r);
            (l[12000..].iter().map(|v| v * v).sum::<f32>() / 12000.0).sqrt()
        };
        let flat = comp(&[(1012, 0.0)]);
        let boosted = comp(&[(12, 10.0)]);
        // the compressed boost grows less than the 12+ dB the shelf adds
        assert!(boosted / flat < 3.0, "{boosted} {flat}");
    }

    #[test]
    fn mics_and_mic_position() {
        assert_eq!(MICS.len(), 7);
        for m in ["Condenser 87", "Condenser 414", "Dynamic 20", "Dynamic 57", "Dynamic 421", "Dynamic 609", "Ribbon 121"] {
            assert!(MICS.contains(&m));
        }
        let tone = |f: f32| -> Vec<f32> { (0..24000).map(|i| 0.02 * (crate::util::TAU * f * i as f32 / 48000.0).sin()).collect() };
        let lvl = |set: &[(u32, f32)], f: f32| {
            let mut a = AmpDesigner::new(48000.0);
            a.set(30, 0.0);
            a.set(1, 1.0);
            for &(id, v) in set {
                a.set(id, v);
            }
            let (mut l, mut r) = (tone(f), tone(f));
            a.process(&mut l, &mut r);
            (l[12000..].iter().map(|v| v * v).sum::<f32>() / 12000.0).sqrt()
        };
        // towards the rim: brighter and thinner
        assert!(lvl(&[(14, 1.0)], 4000.0) > lvl(&[(14, 0.0)], 4000.0) * 1.2);
        assert!(lvl(&[(14, 1.0)], 100.0) < lvl(&[(14, 0.0)], 100.0));
        // closer: more bass
        assert!(lvl(&[(16, 0.0)], 100.0) > lvl(&[(16, 1.0)], 100.0) * 1.2);
        // the new mics differ from each other
        let a = lvl(&[(21, 4.0)], 5000.0);
        let b = lvl(&[(21, 5.0)], 5000.0);
        assert!((a / b - 1.0).abs() > 0.1);
        // Bass Amp Designer: the mic sliders work there too
        let mut ba = BassAmp::new(48000.0);
        ba.set(1009, 1.0);
        assert_eq!(ba.get(1009), 1.0);
    }

    #[test]
    fn amp_vintage_and_modern_eq_types() {
        assert!(EQ_MODELS.contains(&"Vintage") && EQ_MODELS.contains(&"Modern"));
        let level = |model: f32, f: f32| {
            let mut a = AmpDesigner::new(48000.0);
            a.set(19, model);
            a.set(30, 0.0);
            a.set(1, 2.0);
            let x: Vec<f32> = (0..24000).map(|i| 0.05 * (crate::util::TAU * f * i as f32 / 48000.0).sin()).collect();
            let (mut l, mut r) = (x.clone(), x);
            a.process(&mut l, &mut r);
            (l[12000..].iter().map(|v| v * v).sum::<f32>() / 12000.0).sqrt()
        };
        // Modern scoops the mids against the lows; Vintage is louder than British Bright
        let modern = level(5.0, 650.0) / level(5.0, 150.0);
        let british = level(0.0, 650.0) / level(0.0, 150.0);
        assert!(modern < british * 0.8, "{modern} {british}");
        assert!(level(4.0, 650.0) > level(0.0, 650.0) * 1.1);
    }

    #[test]
    fn amp_fx_sync_free() {
        // free: Hz from the knob
        assert!((amp_fx_hz(5.0, false, 120.0) - 5.0).abs() < 1e-5);
        // synced: knob 0 = four bars, 10 = 1/64; values in between land on note values,
        // triplets included
        assert!((amp_fx_hz(0.0, true, 120.0) - 0.125).abs() < 1e-5);
        assert!((amp_fx_hz(10.0, true, 120.0) - 32.0).abs() < 1e-3);
        let triplet = (0..=100).any(|k| {
            let beats = 2.0 / amp_fx_hz(k as f32 / 10.0, true, 120.0);
            ((beats * 1.5) - (beats * 1.5).round()).abs() < 1e-3 && (beats.log2() - beats.log2().round()).abs() > 0.1
        });
        assert!(triplet);
        // and it follows the tempo
        assert!((amp_fx_hz(0.0, true, 60.0) - 0.0625).abs() < 1e-5);
    }
}

#[cfg(test)]
mod model_tests {
    use super::*;

    #[test]
    fn effects_section_sits_before_presence_and_master() {
        use lg_dsp::Plugin;
        // the effects hook sees the preamplified signal: Master (the power amp) does not change what it receives
        let run = |master: f32| {
            let mut a = AmpDesigner::new(48000.0);
            a.set(6, master);
            let (mut seen, mut out) = (0.0f32, 0.0f32);
            for i in 0..4000 {
                let x = 0.2 * (i as f32 * 0.07).sin();
                let y = a.core.run_fx(0, x, 0.0, 2, |y| {
                    seen = seen.max(y.abs());
                    y
                });
                out = out.max(y.abs());
            }
            (seen, out)
        };
        let (lo, hi) = (run(2.0), run(9.0));
        assert!((lo.0 - hi.0).abs() < 1e-5, "{} {}", lo.0, hi.0);
        // ...while the output after it does follow Master
        assert!((lo.1 - hi.1).abs() > 1e-4, "{} {}", lo.1, hi.1);
    }

    #[test]
    fn models_set_amp_cabinet_and_eq() {
        // every model maps to an amp, EQ and cabinet; groups as Logic lists them
        let models: Vec<&str> = MODELS.iter().copied().filter(|m| !m.starts_with("## ")).collect();
        assert_eq!(models.len(), 25);
        assert!(models.iter().all(|m| model_parts(m).is_some()));
        assert_eq!(MODELS.iter().filter(|m| m.starts_with("## ")).count(), 7);
        assert_eq!(MODELS[16], "British Combo");
        let (a, _, c) = model_parts("Large Tweed Combo").unwrap();
        assert_eq!((AMPS[a], SPEAKERS[c]), ("Tweed Amp", "Tweed 4x10"));
        let set = amp_links(&[(MODEL_ID, MODELS.iter().position(|m| *m == "Pawnshop Combo").unwrap() as f32)]);
        assert_eq!(set.len(), 4);
        assert_eq!(SPEAKERS[set[3].1 as usize], "Pawnshop 1x8");
        // the Transparent Preamp is an Amp choice, not a model
        assert!(AMPS.contains(&"Transparent Preamp") && !MODELS.contains(&"Transparent Preamp"));
        // the default model is the default amp and speaker
        let (a, _, c) = model_parts(MODELS[16]).unwrap();
        assert_eq!((a, c), (0, 1));
    }
}
