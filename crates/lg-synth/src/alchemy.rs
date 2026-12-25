//! Alchemy stand-in ("Alchemist"): four sources (A–D), each a virtual-analog stack, an additive
//! partial bank, a spectral (noisy-partial + formant-noise) resynthesis, or a granular cloud over a
//! source buffer (our own synthesized texture, or the user's sample); per-source filters, two master
//! filters, two AHDSRs, LFOs, the eight Perform knobs, two XY pads, the Perform envelope and the
//! Transform pad (eight snapshots of the Perform section, interpolated by pad position), drive and a
//! delay + reverb. `load_preset_text` reads the plain-text preset Logic stores in projects.
//! Parameter ids = index in Logic's Alchemy Controls view.

use std::sync::{Arc, OnceLock};

use crate::dsp::{self, Adsr, CHUNK, Delay, Fade, Osc, Rng, Room, Svf, SvfMode, Wave};
use crate::poly::{Channel, Ctl, Params, Poly, Voice};
use crate::retro::Lfo;
use lg_dsp::{Instrument, Param, Plugin, Unit};

pub const VA_SHAPES: &[&str] = crate::alchemy_vawaves::NAMES;
/// Source and main filter types (alchemy_filter).
pub const SRC_FILTERS: &[&str] = crate::alchemy_filter::FILTER_TYPES;
pub const MASTER_FILTERS: &[&str] = crate::alchemy_filter::FILTER_TYPES;
/// The master voice section's Trigger Mode (Logic's PlayMode, id 371).
pub const PLAY_MODES: &[&str] = &["Always", "Retrigger", "Legato"];
/// Master voice section: VOICE + (0 Voice Priority, 1 Glide Rate/Time, 2 Wide Unison).
pub const VOICE: u32 = 14960;
/// The VA element's noise oscillator per source: NOISE + s (type), + 4 + s (Vol),
/// + 8 + s (Low Cut), + 12 + s (High Cut).
pub const NOISE: u32 = 14964;
pub const PRIORITIES: &[&str] = &["Newest", "Oldest", "Lowest", "Highest"];
/// The Transform pad: snapshot k's (0–7) Perform value i (0–15) is SNAPV + k × 16 + i; its
/// Snap Vol (dB) SNAPVOL + k; then Snapshot Update, the keyswitch Octave, Rate (seconds, 0
/// Off) and the ModWheel target.
pub const SNAPV: u32 = 31000;
pub const SNAPVOL: u32 = 31128;
pub const SNAP_UPDATE: u32 = 31140;
pub const SNAP_OCTAVE: u32 = 31141;
pub const SNAP_RATE: u32 = 31142;
pub const SNAP_WHEEL: u32 = 31143;
/// Lock Control per Perform control (16): the Transform pad leaves it alone.
pub const SNAP_LOCK: u32 = 31150;
pub const SNAP_OCTAVES: &[&str] = &["Off", "C-2", "C-1", "C0", "C1", "C2", "C3", "C4", "C5", "C6", "C7", "C8"];
/// ModWheel pop-up: None, the 16 Perform controls, the same inverted.
pub fn wheel_targets() -> &'static [&'static str] {
    static T: OnceLock<Vec<&'static str>> = OnceLock::new();
    T.get_or_init(|| {
        let names = ["Control 1", "Control 2", "Control 3", "Control 4", "Control 5", "Control 6", "Control 7", "Control 8", "X1", "Y1", "X2", "Y2", "Attack", "Decay", "Sustain", "Release"];
        let mut v = vec!["None"];
        v.extend(names);
        for n in names {
            v.push(Box::leak(format!("{n} Inv").into_boxed_str()));
        }
        v
    })
}
pub const fn snapv(k: usize, i: usize) -> u32 {
    SNAPV + (k * 16 + i) as u32
}
/// The snapshot cell centres: snapshot 1 at the top left of the 4 × 2 pad.
pub fn snapshot_centre(k: usize) -> (f32, f32) {
    ((k % 4) as f32 * 0.25 + 0.125, 0.75 - (k / 4) as f32 * 0.5)
}
/// The selected snapshot: the one whose cell holds the pad position.
pub fn nearest_snapshot(x: f32, y: f32) -> usize {
    let col = ((x * 4.0).floor() as i32).clamp(0, 3) as usize;
    let row = if y >= 0.5 { 0 } else { 1 };
    row * 4 + col
}
/// Each snapshot's weight at pad position (x, y) (they sum to 1).
pub fn transform_weights(x: f32, y: f32) -> [f32; 8] {
    let mut w = [0.0f32; 8];
    let mut sum = 0.0;
    for (k, wk) in w.iter_mut().enumerate() {
        let (sx, sy) = snapshot_centre(k);
        let d2 = (x - sx).powi(2) + (y - sy).powi(2);
        *wk = 1.0 / (d2 * d2 + 1e-7);
        sum += *wk;
    }
    for wk in &mut w {
        *wk /= sum;
    }
    w
}
pub const GLIDE_MODES: &[&str] = &["Rate", "Time"];
/// Extended parameters: MIDI Mono Mode (MPE: a voice per channel) and its Bend Range.
pub const MONO_MODE: u32 = 14990;
pub const MONO_BEND: u32 = 14991;
pub const MONO_MODES: &[&str] = &["Off", "On (with common base channel 1)", "On (with common base channel 16)"];
pub const NOISE_TYPES: &[&str] = &["White", "Pink", "Brown"];
/// Noise Low Cut / High Cut knob (0–1) → Hz (20 Hz – 20 kHz).
pub fn noise_cut_hz(x: f32) -> f32 {
    20.0 * 1000f32.powf(x.clamp(0.0, 1.0))
}

include!("alchemy_params.rs");

const NP: usize = crate::alchemy_partials::NP; // partials
const NSPEC: usize = 8;
const GRAIN_ROOT: f32 = 130.812_78; // C3 (MIDI 48)

struct Banks {
    amp: [[f32; NP]; NSPEC],
    ratio: [[f32; NP]; NSPEC],
    /// Granular source: 2 s of evolving texture at GRAIN_ROOT.
    grain: Vec<f32>,
}

fn banks() -> &'static Banks {
    static B: OnceLock<Banks> = OnceLock::new();
    B.get_or_init(|| {
        let mut amp = [[0.0f32; NP]; NSPEC];
        let mut ratio = [[0.0f32; NP]; NSPEC];
        for s in 0..NSPEC {
            for k in 0..NP {
                let n = (k + 1) as f32;
                let (a, r) = match s {
                    0 => (if k == 0 { 1.0 } else { 0.0 }, n), // sine
                    1 => (
                        if [1, 2, 3, 4, 6, 8, 10, 12, 16].contains(&(k + 1)) {
                            0.7 / n.sqrt()
                        } else {
                            0.0
                        },
                        n,
                    ), // organ
                    2 => (if k % 2 == 0 { 1.0 / n } else { 0.0 }, n), // square / hollow
                    3 => (1.0 / n, n),                        // saw
                    4 => (
                        (-((n * 130.0 - 750.0) / 250.0).powi(2)).exp()
                            + 0.7 * (-((n * 130.0 - 1150.0) / 300.0).powi(2)).exp()
                            + 0.3 * (-((n * 130.0 - 2800.0) / 500.0).powi(2)).exp()
                            + 0.05 / n,
                        n,
                    ), // vocal "ah"
                    5 => (1.0 / (1.0 + ((n - 9.0) / 3.0).powi(2)), n), // glassy band
                    6 => (1.0 / n.powf(0.6), n * (1.0 + 0.0009 * n * n)), // stiff-string / metallic
                    _ => (0.8 / n.powf(0.8), n.powf(1.12)),   // bell (inharmonic)
                };
                amp[s][k] = a;
                ratio[s][k] = r;
            }
            let sum: f32 = amp[s].iter().sum();
            for a in &mut amp[s] {
                *a /= sum.max(1e-6) / 1.2;
            }
        }
        // granular texture: additive morph sine→vocal→glass with breath noise
        let rate = 48000.0f32;
        let n = (rate * 2.0) as usize;
        let mut grain = vec![0.0f32; n];
        let mut rng = Rng::new(77);
        let mut lp = 0.0f32;
        for (i, g) in grain.iter_mut().enumerate() {
            let t = i as f32 / rate;
            let x = t / 2.0;
            let mut s = 0.0;
            for k in 0..24 {
                let kf = (k + 1) as f32;
                let a = amp[4][k] * (1.0 - x)
                    + amp[5][k] * x
                    + amp[3][k] * 0.3 * (0.5 + 0.5 * (t * 1.3 + kf).sin());
                s += a * (std::f32::consts::TAU * GRAIN_ROOT * kf * t).sin();
            }
            lp += (rng.bipolar() - lp) * 0.2;
            *g = s * 0.8 + lp * 0.05;
        }
        let peak = grain.iter().fold(0.0f32, |a, &b| a.max(b.abs()));
        for g in &mut grain {
            *g /= peak.max(1e-6);
        }
        Banks { amp, ratio, grain }
    })
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum Kind {
    #[default]
    Off,
    Va,
    Additive,
    Spectral,
    Granular,
}

#[derive(Clone, Copy, Debug, Default)]
struct SourceCfg {
    kind: Kind,
    /// More elements of the source that sound with `kind` (Granular + VA, Additive + Spectral …).
    also: [Kind; 2],
    nalso: u8,
    /// Additive and Spectral both on: both play.
    both: bool,
    /// How much of the source goes to main filter 2 rather than 1 (the F1/F2 knob).
    route: f32,
    noise: bool,
    vol: f32,
    pan: f32,
    semis: f32,
    position: f32,
    speed: f32,
    /// Sample Tempo (0: Off).
    stempo: f32,
    density: f32,
    /// The granular element's own settings (alchemy_gran).
    gran: crate::alchemy_gran::GranCfg,
    /// Pitch correction of the additive / spectral partials (alchemy_pitch).
    pitchc: crate::alchemy_pitch::PitchCfg,
    va_shape: u8,
    va_sym: f32,
    va_detune: f32,
    va_num: usize,
    va_sync: f32,
    /// VA Phase: a fixed start point (0–99.9 %), or random on each trigger (100 %).
    va_phase: f32,
    /// The noise oscillator: type (White, Pink, Brown), level and its band (Hz).
    noise_type: u8,
    noise_vol: f32,
    noise_lo: f32,
    noise_hi: f32,
    keytrack: bool,
    /// The three source filters: (type, cutoff knob, res knob, drive knob, on); parallel or not.
    sf: [(u8, f32, f32, f32, bool); 3],
    sf_par: bool,
    /// Keyscale (0 Key+PBend, 1 Key, 2 Off) and Wait (seconds before the source starts).
    keyscale: u8,
    wait: f32,
    /// The Send pop-up: 0 F1/F2, 1–4 F1 and FX A–D, 5–8 F2 and FX A–D.
    send: u8,
    /// The additive / spectral / formant settings (alchemy_partials).
    part: crate::alchemy_partials::PartCfg,
    /// The Analyzed formant section (alchemy_formant).
    ana: crate::alchemy_formant::Analyzed,
    /// The Sampler element (alchemy_zones): on, its Volume, and how the zones play.
    samp: bool,
    samp_vol: f32,
    play: crate::alchemy_zones::PlayCfg,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct AlchShared {
    rate: f32,
    src: [SourceCfg; 4],
    m_cut: f32,
    m_res: f32,
    m_type: u8,
    m_on: bool,
    f2_type: u8,
    /// Each main filter's FX amount (the rest goes straight to the outputs).
    m_fx: f32,
    f2_fx: f32,
    /// Which effects rack each main filter's FX share goes to (0 Main, 1–4 A–D).
    m_rack: u8,
    f2_rack: u8,
    m_drive: f32,
    f2_on: bool,
    f2_cut: f32,
    f2_res: f32,
    f2_drive: f32,
    /// Main filters in series (0) or parallel (1).
    par: f32,
    env_amt: f32,
    amp_env: [f32; 4],
    filt_env: [f32; 4],
    vel_sens: f32,
    glide: f32,
    /// Glide Time (a fixed time whatever the interval) rather than Rate (a fixed speed).
    glide_time: bool,
    /// Wide unison mode (VA unison oscillators hard panned, detune up to ±2 semitones).
    wide: bool,
    /// Set per note by the instrument: restart the envelopes / sources (else play legato), and
    /// the pitch to glide from (NaN: no glide).
    retrig: bool,
    from: f32,
    /// Per-source voice section (alchemy_voices): the sources' own values and glide starts.
    vs: voices::Cfg,
    sfrom: [f32; 4],
    /// The MIDI channel of the note being started (MIDI Mono Mode).
    chan: u8,
    tune: f32,
    lfo1: f32,
    lfo2: f32,
    character: f32,
    /// Master Vol (as a gain) and Pan, per voice (modulation targets).
    vol: f32,
    pan: f32,
    /// The note counters the Note Property sources read (set before each note on).
    note_index: u32,
    arp_index: u32,
    speed: f32,
    /// The arpeggiator step's pan, Arp Mod values and playhead for the next note.
    note_pan: f32,
    arp_mod: [f32; 2],
    playhead: f32,
    /// Per-source arpeggiators: the sources the next note plays (bit s = source A–D) and where
    /// it came from (0 a key, 1–4 the arpeggiator of source A–D), and each arpeggiator's last
    /// playhead and Arp Mod values (the Playhead / ArpMod A–D sources).
    smask: u8,
    origin: u8,
    phs: [f32; 4],
    ams: [[f32; 2]; 4],
    /// The zones the next note plays (note on: Attack groups; note off: Release groups) and the
    /// serial number its players get.
    zhits: crate::alchemy_zones::Hits,
    zrel: crate::alchemy_zones::Hits,
    zserial: u64,
    /// Morph XY / Linear: each source's weight for the content (Additive, Spectral), the
    /// analysed formant and the timing (Envelope), so the voice morphs the sources' data.
    mw: Option<MorphW>,
    /// The project tempo (Sample Tempo follows it).
    bpm: f32,
}

#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct MorphW {
    add: [f32; 4],
    spec: [f32; 4],
    form: [f32; 4],
    env: [f32; 4],
    /// The Pitch morph's weights: whose melody (pitch contour) the data plays.
    pitch: [f32; 4],
}

#[derive(Clone, Copy, Debug, Default)]
struct Grain {
    pos: f32,
    inc: f32,
    age: f32,
    len: f32,
    pan: f32,
    gain: f32,
}

#[derive(Clone)]
struct SrcState {
    osc: [Osc; 8],
    sync: Osc,
    ph: [f32; NP],
    jit: [f32; NP],
    grains: [Grain; crate::alchemy_gran::GRAINS],
    gpos: f32,
    /// The granular position's direction (Forward/Back loops).
    gdir: f32,
    gnext: f32,
    sf: [[crate::alchemy_filter::AFilt; 2]; 3],
    nf: Svf,
    ps: crate::alchemy_partials::PartState,
    /// The spectral pass's partial state and phases when Additive and Spectral both play.
    ps2: crate::alchemy_partials::PartState,
    ph2: [f32; NP],
    /// The Analyzed formant filter's smoothed gain per partial (negative: not started), and the
    /// spectral pass's when Additive and Spectral both play.
    fg: [f32; NP],
    fg2: [f32; NP],
    /// The additive data's play time (seconds), direction (Forward/Back) and whether the next
    /// block starts the note (its start phases).
    at: f32,
    adir: f32,
    astart: bool,
    /// Position as last seen: when it moves (modulated) the play time follows it.
    apos: f32,
    /// The noise oscillator: pink (Kellet) / brown filter state, its Low Cut and High Cut.
    pink: [f32; 3],
    brown: f32,
    nlo: [dsp::OnePole; 2],
    nhi: [dsp::OnePole; 2],
    /// The spectral element's inverse-FFT overlap-add (alchemy_osc) and its analysed columns.
    ifft: crate::alchemy_osc::SpecIfft,
    pv: crate::alchemy_mdata::PvCache,
}

impl Default for SrcState {
    fn default() -> Self {
        SrcState {
            osc: [Osc::default(); 8],
            sync: Osc::default(),
            ph: [0.0; NP],
            jit: [1.0; NP],
            grains: [Grain::default(); crate::alchemy_gran::GRAINS],
            gpos: 0.0,
            gdir: 1.0,
            gnext: 0.0,
            sf: Default::default(),
            nf: Svf::default(),
            ps: Default::default(),
            ps2: Default::default(),
            ph2: [0.0; NP],
            fg: [-1.0; NP],
            fg2: [-1.0; NP],
            at: 0.0,
            adir: 1.0,
            astart: true,
            apos: 0.0,
            pink: [0.0; 3],
            brown: 0.0,
            nlo: Default::default(),
            nhi: Default::default(),
            ifft: Default::default(),
            pv: Default::default(),
        }
    }
}

pub(crate) struct AlchVoice {
    on: bool,
    note: u8,
    vel: f32,
    pitch: f32,
    target: f32,
    src: [SrcState; 4],
    amp: Adsr,
    fenv: Adsr,
    mf: [crate::alchemy_filter::AFilt; 2],
    f2: [crate::alchemy_filter::AFilt; 2],
    /// What goes past the effects (the main filters' FX amounts below 100 %), this block.
    pub(crate) dry: [(f32, f32); CHUNK],
    pub(crate) dry_n: usize,
    /// What goes to effects racks A–D this block (after the voice's level), and before it.
    pub(crate) rk: [[(f32, f32); CHUNK]; 4],
    pub(crate) rk_used: [bool; 4],
    rk_raw: [[(f32, f32); CHUNK]; 4],
    rng: Rng,
    fade: Fade,
    killing: bool,
    level: f32,
    sample: Option<Arc<(Vec<f32>, f32)>>,
    mix: [(f32, f32); CHUNK],
    /// What the sources send to main filter 2 (their F1/F2 knob).
    mix2: [(f32, f32); CHUNK],
    /// The voice's modulators, its modulated settings (when a rack moves them) and levels
    /// (sources A–D, main filters 1–2) for the envelope followers.
    pub(crate) mv: crate::alchemy_mod::ModVoice,
    legato: bool,
    /// Glide speed in semitones per second (infinite: no glide).
    gspeed: f32,
    /// Per-source glide (alchemy_voices): each source's pitch and glide speed, and the sources
    /// silenced by their own Num.
    sp: [f32; 4],
    sgsp: [f32; 4],
    vmute: u8,
    /// This voice's own aftertouch (polyphonic, or its channel's in MIDI Mono Mode) and mod
    /// wheel (NaN: the channel-wide ones).
    pat: f32,
    cc1: f32,
    /// MIDI Mono Mode: the voice's channel and its own pitch bend (semitones).
    chan: u8,
    mpe_bend: f32,
    /// Seconds since the note started.
    age: f32,
    /// The arpeggiator step's pan for this note.
    npan: f32,
    /// Per-source arpeggiators: the sources this voice plays and where its note came from.
    smask: u8,
    origin: u8,
    own: Option<AlchShared>,
    ov: crate::alchemy_mod::Overlay,
    lv: [f32; 6],
    /// The sample zones (alchemy_zones) and the zones this voice plays per source.
    zdoc: Option<Arc<crate::alchemy_zones::ZoneDoc>>,
    zp: [[crate::alchemy_zones::Player; crate::alchemy_zones::MAX_HITS]; 4],
    held: bool,
    zr: [(f32, f32); CHUNK],
}

impl AlchVoice {
    fn new(seed: u32) -> AlchVoice {
        AlchVoice {
            on: false,
            note: 60,
            vel: 1.0,
            pitch: 60.0,
            target: 60.0,
            src: Default::default(),
            amp: Adsr::default(),
            fenv: Adsr::default(),
            mf: Default::default(),
            f2: Default::default(),
            dry: [(0.0, 0.0); CHUNK],
            dry_n: 0,
            rk: [[(0.0, 0.0); CHUNK]; 4],
            rk_used: [false; 4],
            rk_raw: [[(0.0, 0.0); CHUNK]; 4],
            rng: Rng::new(seed),
            fade: Fade::default(),
            killing: false,
            level: 0.0,
            sample: None,
            mix: [(0.0, 0.0); CHUNK],
            mix2: [(0.0, 0.0); CHUNK],
            mv: Default::default(),
            legato: false,
            gspeed: f32::INFINITY,
            sp: [60.0; 4],
            sgsp: [f32::INFINITY; 4],
            vmute: 0,
            pat: f32::NAN,
            cc1: f32::NAN,
            chan: 0,
            mpe_bend: 0.0,
            age: 0.0,
            npan: 0.0,
            smask: 15,
            origin: 0,
            own: None,
            ov: Default::default(),
            lv: [0.0; 6],
            zdoc: None,
            zp: Default::default(),
            held: false,
            zr: [(0.0, 0.0); CHUNK],
        }
    }
}

fn spec_at(pos: f32) -> (usize, usize, f32) {
    let x = pos.clamp(0.0, 1.0) * (NSPEC - 1) as f32;
    let a = (x as usize).min(NSPEC - 2);
    (a, a + 1, x - a as f32)
}

impl AlchVoice {
    /// Starts players for the zones in the shared hits (note on: Attack, note off: Release).
    fn start_zones(&mut self, sh: &AlchShared, release: bool) {
        let Some(zd) = self.zdoc.clone() else { return };
        let hits = if release { &sh.zrel } else { &sh.zhits };
        for s in 0..4 {
            if !sh.src[s].samp || self.smask & (1 << s) == 0 {
                continue;
            }
            for &(g, z, gain) in hits.of(s) {
                let Some(gr) = zd.src[s].groups.get(g as usize) else { continue };
                let Some(zn) = gr.zones.get(z as usize) else { continue };
                let mut p = crate::alchemy_zones::Player::start(zn, &sh.src[s].play, g, z, gain, sh.zserial);
                if release {
                    p.release = true;
                    if gr.fade > 0.0 {
                        // a release group with a Fade fades in, crossfading with the others
                        p.fade = 0.0;
                        p.fade_step = 1.0 / (crate::alchemy_zones::fade_seconds(gr.fade) * sh.rate).max(1.0);
                    }
                }
                let slot = self.zp[s].iter().position(|q| !q.on).unwrap_or(0);
                self.zp[s][slot] = p;
            }
        }
    }

    /// Players of a group sounding in this voice: (source, slot, serial).
    pub(crate) fn group_players(&self, s: usize, g: u8) -> impl Iterator<Item = (usize, u64)> + '_ {
        self.zp[s].iter().enumerate().filter(move |(_, p)| p.on && p.group == g && p.fade_step >= 0.0).map(|(k, p)| (k, p.serial))
    }

    /// Fades a player out quickly (group Poly stealing).
    pub(crate) fn steal(&mut self, s: usize, k: usize, rate: f32) {
        self.zp[s][k].fade_step = -1.0 / (0.005 * rate);
    }
}

impl Voice<AlchShared> for AlchVoice {
    fn start(&mut self, note: u8, velocity: u8, sh: &AlchShared, _ctl: &Ctl) {
        let rate = sh.rate;
        let was = self.on && !self.killing;
        self.on = true;
        self.killing = false;
        self.note = note;
        self.vel = velocity.max(1) as f32 / 127.0;
        self.target = note as f32;
        // a voice moved to a new note without a trigger plays on (legato): its envelopes,
        // sources and modulators carry on
        self.legato = was && !sh.retrig;
        self.chan = sh.chan;
        if !self.legato {
            self.mpe_bend = 0.0;
        }
        if sh.from.is_finite() && sh.glide > 0.0 {
            if !self.legato {
                self.pitch = sh.from;
            }
            // Rate: a fixed speed (an octave per Glide time), so wider intervals take longer;
            // Time: the same time whatever the interval
            let dist = (self.target - self.pitch).abs();
            self.gspeed = if sh.glide_time { dist.max(1e-3) / sh.glide } else { 12.0 / sh.glide };
        } else {
            self.pitch = self.target;
            self.gspeed = f32::INFINITY;
        }
        // each source with its own voice values glides by them
        for s in 0..4 {
            let (from, glide, time) = if sh.vs.own[s] { (sh.sfrom[s], sh.vs.glide[s], sh.vs.gtime[s]) } else { (sh.from, sh.glide, sh.glide_time) };
            if from.is_finite() && glide > 0.0 {
                if !self.legato {
                    self.sp[s] = from;
                }
                let dist = (self.target - self.sp[s]).abs();
                self.sgsp[s] = if time { dist.max(1e-3) / glide } else { 12.0 / glide };
            } else {
                self.sp[s] = self.target;
                self.sgsp[s] = f32::INFINITY;
            }
        }
        if !self.legato {
            self.age = 0.0;
            self.vmute = 0;
            self.pat = f32::NAN;
            self.cc1 = f32::NAN;
        }
        self.mv.fresh = true;
        self.mv.note = note;
        self.mv.vel = self.vel;
        self.mv.index = sh.note_index;
        self.mv.arp_index = sh.arp_index;
        self.mv.speed = sh.speed;
        self.mv.arp_mod = sh.arp_mod;
        self.mv.playhead = sh.playhead;
        self.mv.phs = sh.phs;
        self.mv.ams = sh.ams;
        self.smask = sh.smask;
        self.origin = sh.origin;
        self.npan = sh.note_pan;
        if !self.legato {
            self.mv.key = note as f32;
        }
        {
            let legato = self.legato;
            for (i, s) in self.src.iter_mut().enumerate() {
                if !voices::restarts(was, legato, sh.vs.own[i], sh.vs.trig[i]) {
                    continue;
                }
                // VA Phase: 0–99.9 % a fixed start point, 100 % random on each trigger
                let ph = sh.src[i].va_phase;
                for o in &mut s.osc {
                    o.phase = if ph >= 0.999 { self.rng.unit() } else { ph };
                }
                for k in 0..NP {
                    s.ph[k] = self.rng.unit();
                    s.jit[k] = 1.0;
                }
                s.grains = [Grain::default(); crate::alchemy_gran::GRAINS];
                if !was {
                    s.ps.start(self.rng.next_u32());
                    s.ps2.start(self.rng.next_u32());
                }
                s.gpos = sh.src[i].position;
                s.gdir = 1.0;
                s.gnext = 0.0;
                s.at = -1.0;
                s.fg = [-1.0; NP];
                s.fg2 = [-1.0; NP];
                // the partials start at their own levels (no ramp from the last note's)
                s.ps.primed = false;
                s.ps2.primed = false;
                s.ifft.reset(self.rng.next_u32());
                s.adir = 1.0;
                s.astart = true;
                if !was {
                    for f in s.sf.iter_mut().flatten() {
                        f.reset();
                    }
                }
                s.nf = Svf::new(SvfMode::Band, 1200.0, 0.8, rate);
            }
        }
        self.held = true;
        if !self.legato {
            self.zp = Default::default();
            self.start_zones(sh, false);
        }
        let [a, d, su, r] = sh.amp_env;
        self.amp.set(a, d, su, r, rate);
        let [a, d, su, r] = sh.filt_env;
        self.fenv.set(a, d, su, r, rate);
        if self.legato {
            self.amp.gate_on();
            self.fenv.gate_on();
        } else {
            self.amp.trigger();
            self.fenv.trigger();
            for f in &mut self.mf {
                f.reset();
            }
        }
    }
    fn release(&mut self, sh: &AlchShared, _ctl: &Ctl) {
        self.held = false;
        // Attack groups with a Fade fade out from the note off; Release groups start
        if let Some(zd) = self.zdoc.clone() {
            for (s, ps) in self.zp.iter_mut().enumerate() {
                for p in ps.iter_mut().filter(|p| p.on && !p.release) {
                    if let Some(g) = zd.src[s].groups.get(p.group as usize)
                        && g.fade > 0.0
                    {
                        p.fade_step = -1.0 / (crate::alchemy_zones::fade_seconds(g.fade) * sh.rate).max(1.0);
                    }
                }
            }
            self.start_zones(sh, true);
        }
        self.mv.release();
        self.amp.gate_off();
        self.fenv.gate_off();
    }
    fn kill(&mut self, rate: f32) {
        if self.on {
            self.killing = true;
            self.fade.start(0.004, rate);
        }
    }
    fn render(&mut self, l: &mut [f32], r: &mut [f32], sh: &AlchShared, ctl: &Ctl) {
        let own;
        let sh = match self.own {
            Some(o) => {
                own = o;
                &own
            }
            None => sh,
        };
        let rate = sh.rate;
        let b = banks();
        // glide: linear in semitones, at the speed the note started with
        let step = self.gspeed * l.len() as f32 / rate;
        if (self.target - self.pitch).abs() <= step || !step.is_finite() {
            self.pitch = self.target;
        } else {
            self.pitch += step.copysign(self.target - self.pitch);
        }
        for s in 0..4 {
            let step = self.sgsp[s] * l.len() as f32 / rate;
            if !sh.vs.own[s] {
                self.sp[s] = self.pitch;
            } else if (self.target - self.sp[s]).abs() <= step || !step.is_finite() {
                self.sp[s] = self.target;
            } else {
                self.sp[s] += step.copysign(self.target - self.sp[s]);
            }
        }
        let vib = sh.lfo1 * if self.cc1.is_finite() { self.cc1 } else { ctl.mod_wheel } * 0.4;
        let base = self.pitch + sh.tune + ctl.bend + self.mpe_bend + vib;
        let n = l.len();
        // master filter
        let fe = self.fenv.level;
        let key = (self.pitch - 60.0) / 12.0;
        let cut = (sh.m_cut * 9.97
            + sh.env_amt * fe * 5.5 * self.vel * self.vel
            + key * 0.5
            + sh.lfo2 * 0.3
            + (ctl.brightness - 0.5))
            .clamp(0.0, 10.0);
        let fc = (20.0 * 2f32.powf(cut)).min(rate * 0.45);
        for c in 0..2 {
            self.mf[c].set(sh.m_type as usize, fc, sh.m_res, sh.m_drive, rate);
            self.f2[c].set(sh.f2_type as usize, crate::alchemy_filter::cutoff_hz(sh.f2_cut), sh.f2_res, sh.f2_drive, rate);
        }
        // scratch mix of the four sources (stereo), at most CHUNK long
        let mut bl = [0.0f32; CHUNK];
        let mut br = [0.0f32; CHUNK];
        let held = self.held;
        'src: for si in 0..4 {
            let c = sh.src[si];
            // Wait: the source starts a while after the key
            if (c.kind == Kind::Off && !c.samp) || c.vol <= 0.0 || self.age < c.wait || (self.smask & !self.vmute) & (1 << si) == 0 {
                continue;
            }
            // Keyscale: Key+PBend follows notes and bend, Key only notes, Off neither (C3)
            let bs = base - self.pitch + self.sp[si];
            let hz = lg_dsp::midi_hz(match c.keyscale {
                1 => bs - ctl.bend,
                2 => 60.0 + sh.tune,
                _ => bs,
            } + c.semis);
            let st = &mut self.src[si];
            let kt = if c.keytrack { 2f32.powf(key * 0.5) } else { 1.0 };
            let mut filt_on = [false; 3];
            for (k, &(ty, cut, res, drv, on)) in c.sf.iter().enumerate() {
                filt_on[k] = on && !crate::alchemy_filter::transparent(ty as usize, cut);
                if filt_on[k] {
                    for f in &mut st.sf[k] {
                        f.set(ty as usize, crate::alchemy_filter::cutoff_hz(cut) * kt, res, drv, rate);
                    }
                }
            }
            let (pl, pr) = ((1.0 - c.pan).sqrt(), (1.0 + c.pan).sqrt());
            let vol = c.vol;
            // the source's elements, one after the other, summed (one element: just it)
            let ne = 1 + c.nalso as usize;
            let (mut accl, mut accr) = ([0.0f32; CHUNK], [0.0f32; CHUNK]);
            for ei in 0..ne {
            let c = SourceCfg { kind: if ei == 0 { c.kind } else { c.also[ei - 1] }, ..c };
            match c.kind {
                Kind::Va => {
                    let nos = c.va_num.clamp(1, 8);
                    let wave = match c.va_shape {
                        0 => Wave::Sine,
                        1 => Wave::Pulse,
                        3 => Wave::Triangle,
                        _ => Wave::Saw,
                    };
                    let table = c.va_shape >= 4;
                    let tshape = c.va_shape as usize;
                    let g = vol / (nos as f32).sqrt();
                    // the source Pan: a pan for one oscillator, a balance for a unison stack
                    let (bl_g, br_g) = if nos == 1 {
                        (pl, pr)
                    } else {
                        ((1.0 - c.pan).min(1.0), (1.0 + c.pan).min(1.0))
                    };
                    // each unison oscillator's step and pan gains, once per block
                    let mut u_inc = [0.0f32; 8];
                    let mut u_pan = [(0.0f32, 0.0f32); 8];
                    let mut u_mip = [0usize; 8];
                    for u in 0..nos {
                        let (d, p) = unison_spread(sh.wide, u, nos, c.va_detune);
                        u_inc[u] = hz * dsp::semis(d) / rate;
                        u_pan[u] = ((1.0 - p).sqrt(), (1.0 + p).sqrt());
                        if table {
                            let k = if c.va_sync > 0.0 { 1.0 + c.va_sync * 4.0 } else { 1.0 };
                            u_mip[u] = crate::alchemy_vawaves::mip(u_inc[u] * k);
                        }
                    }
                    for i in 0..n {
                        let mut sl = 0.0;
                        let mut sr = 0.0;
                        for u in 0..nos {
                            let inc = u_inc[u];
                            let x = if c.va_sync > 0.0 {
                                let wrapped = st.sync.advance(inc);
                                if wrapped {
                                    st.osc[u].phase = 0.0;
                                }
                                if table {
                                    crate::alchemy_vawaves::tick_mip(&mut st.osc[u], tshape, inc * (1.0 + c.va_sync * 4.0), u_mip[u], c.va_sym)
                                } else {
                                    st.osc[u].next(wave, inc * (1.0 + c.va_sync * 4.0), c.va_sym)
                                }
                            } else if table {
                                crate::alchemy_vawaves::tick_mip(&mut st.osc[u], tshape, inc, u_mip[u], c.va_sym)
                            } else {
                                st.osc[u].next(wave, inc, c.va_sym)
                            };
                            sl += x * u_pan[u].0;
                            sr += x * u_pan[u].1;
                        }
                        bl[i] = sl * g * bl_g;
                        br[i] = sr * g * br_g;
                    }
                }
                Kind::Additive | Kind::Spectral => {
                  // Additive and Spectral both on (Add+Spec): the additive pass, then the spectral
                  // one on its own partial state, summed
                  let mut first = ([0.0f32; CHUNK], [0.0f32; CHUNK]);
                  let passes = if c.both { 2 } else { 1 };
                  for pass in 0..passes {
                    if pass == 1 {
                        std::mem::swap(&mut st.ps, &mut st.ps2);
                        std::mem::swap(&mut st.ph, &mut st.ph2);
                        std::mem::swap(&mut st.fg, &mut st.fg2);
                        first.0[..n].copy_from_slice(&bl[..n]);
                        first.1[..n].copy_from_slice(&br[..n]);
                    }
                    let pos = (c.position + sh.character * 0.5).clamp(0.0, 1.0);
                    let (a0, a1, t) = spec_at(pos);
                    let spectral = if c.both { pass == 1 } else { c.kind == Kind::Spectral };
                    // the content's partials (the bank morph), through the partial engine
                    let mut ba = [0.0f32; NP];
                    let mut bq = [0.0f32; NP];
                    let mut dpan = [0.0f32; NP];
                    // the spectral pass plays the source's spectral data when it has some, else (like
                    // the additive pass) its additive data, else the built-in banks; morphing, the
                    // sources' data morphed (alchemy_mdata)
                    use crate::alchemy_mdata::{self as md, Data, Part};
                    let mut parts_slot: [Option<Part>; 4] = [None, None, None, None];
                    let mut n_parts = 0usize;
                    if let Some(z) = self.zdoc.as_ref() {
                        let pick = |s: usize, w: f32, wf: f32, we: f32, wp: f32| -> Option<Part> {
                            let zs = &z.src[s];
                            let data = zs.spec.clone().filter(|d| spectral && !d.is_empty()).map(Data::Spec).or_else(|| zs.add.clone().filter(|d| !d.is_empty()).map(Data::Add))?;
                            Some(Part { data, form: zs.formant.clone().filter(|f| !f.is_empty()), w, wf, we, wp })
                        };
                        match sh.mw {
                            Some(m) => {
                                for s in 0..4 {
                                    if let Some(p) = pick(s, if spectral { m.spec[s] } else { m.add[s] }, m.form[s], m.env[s], m.pitch[s]) {
                                        parts_slot[n_parts] = Some(p);
                                        n_parts += 1;
                                    }
                                }
                            }
                            None => {
                                if let Some(p) = pick(si, 1.0, 1.0, 1.0, 1.0) {
                                    parts_slot[0] = Some(p);
                                    n_parts = 1;
                                }
                            }
                        }
                        // elemental morphing only between sources analysed with the same engine
                        if let Some(top) = parts_slot[..n_parts].iter().flatten().max_by(|a, b| a.w.total_cmp(&b.w)).map(|p| matches!(p.data, Data::Spec(_))) {
                            let mut w = 0;
                            for r in 0..n_parts {
                                if parts_slot[r].as_ref().is_some_and(|p| matches!(p.data, Data::Spec(_)) == top) {
                                    if w != r {
                                        parts_slot[w] = parts_slot[r].take();
                                    }
                                    w += 1;
                                } else {
                                    parts_slot[r] = None;
                                }
                            }
                            n_parts = w;
                        }
                        if parts_slot[..n_parts].iter().flatten().all(|p| p.w <= 0.0) {
                            for slot in &mut parts_slot[..n_parts] {
                                *slot = None;
                            }
                            n_parts = 0;
                        }
                    }
                    let parts_arr: Option<[Part; 4]> = parts_slot[0].take().map(|first| {
                        let p1 = parts_slot[1].take().unwrap_or_else(|| first.clone());
                        let p2 = parts_slot[2].take().unwrap_or_else(|| first.clone());
                        let p3 = parts_slot[3].take().unwrap_or_else(|| first.clone());
                        [first, p1, p2, p3]
                    });
                    let parts: &[Part] = match parts_arr.as_ref() {
                        Some(arr) => &arr[..n_parts],
                        None => &[],
                    };
                    let has = !parts.is_empty();
                    let mut mm_buf = [0.0f32; md::MAX_MARKERS];
                    let mm_len = if has { md::timeline_buf(parts, &mut mm_buf) } else { 0 };
                    let mm = &mm_buf[..mm_len];
                    let heavy_idx = parts.iter().enumerate().max_by(|a, b| a.1.w.total_cmp(&b.1.w)).map(|(i, _)| i);
                    let is_spec = heavy_idx.is_some_and(|i| matches!(parts[i].data, Data::Spec(_)));
                    let form = c.ana.on && parts.iter().any(|p| p.form.is_some());
                    let mut at = 0.0;
                    if has {
                        let dur = mm.last().copied().unwrap_or(0.0).max(1e-3);
                        // the data at its play position (Position, Speed, loop mode): Position
                        // moving (modulated) leads the play time; while it rests, Speed moves it
                        if st.at < 0.0 || (c.position - st.apos).abs() > 1e-5 {
                            // the data starts at its start marker (S)
                            let start = mm.first().copied().unwrap_or(0.0);
                            st.at = (c.position * dur).max(start);
                        }
                        st.apos = c.position;
                        at = st.at;
                        if pass + 1 == passes {
                            let (t, dir) = crate::alchemy_add::advance(st.at, st.adir, n as f32 / rate * c.speed * 5.0 * tempo_k(&c, sh), c.play.mode, c.play.ls * dur, c.play.le * dur, dur, self.held);
                            st.at = t;
                            st.adir = dir;
                        }
                    }
                    let mut cfg = c.part;
                    let paths = crate::alchemy_osc::dsp_paths();
                    let mut noisy = [false; NP];
                    if has {
                        if md::fill(parts, mm, at, &mut ba, &mut bq, &mut dpan) {
                            // every bin a sine at its own frequency (transposed by the note against the root)
                            cfg.num = NP;
                            cfg.pvar = 1.0;
                            // played by inverse FFT: analysed bins at their measured frequencies
                            if paths.spectral_ifft && spectral {
                                md::refine_spec(parts, mm, at, &mut bq, &mut noisy, &mut st.pv);
                            }
                        }
                        if let Some(Part { data: Data::Add(d), .. }) = heavy_idx.map(|i| &parts[i])
                            && std::mem::take(&mut st.astart)
                        {
                            // both passes start from the analysed phases (Add+Spec adds up in phase)
                            for k in 0..NP.min(d.phase.len()) {
                                st.ph[k] = d.phase[k];
                                st.ph2[k] = d.phase[k];
                            }
                        }
                        // spectral Pitch mode: every bin's sine starts from its analysed phase
                        if let Some(Part { data: Data::Spec(d), .. }) = heavy_idx.map(|i| &parts[i])
                            && std::mem::take(&mut st.astart)
                        {
                            for k in 1..NP.min(crate::alchemy_spec::BINS) {
                                if let Some(p) = d.phase_at(at, k) {
                                    st.ph[k] = p;
                                    st.ph2[k] = p;
                                }
                            }
                        }
                    }
                    for k in 0..NP {
                        if has {
                            break;
                        }
                        bq[k] = b.ratio[a0][k] * (1.0 - t) + b.ratio[a1][k] * t;
                        let mut a = b.amp[a0][k] * (1.0 - t) + b.amp[a1][k] * t;
                        if spectral {
                            // slowly wandering partial levels: the "alive" resynthesised sound
                            st.jit[k] += (self.rng.unit() * 2.0 - st.jit[k]) * (0.02 + 0.2 * c.speed);
                            a *= st.jit[k];
                        }
                        ba[k] = a;
                    }
                    let mut pa = [0.0f32; NP];
                    let mut pf = [0.0f32; NP];
                    let mut pp = [0.0f32; NP];
                    let used = crate::alchemy_partials::process(&cfg, spectral, &ba, &bq, hz, n as f32 / rate, rate * 0.45, &mut st.ps, &mut pa, &mut pf, &mut pp);
                    // pitch correction: each partial pulled toward its rule's pitch
                    let pw = c.pitchc.weight(st.ps.t);
                    if pw > 0.0 {
                        for k in 0..used {
                            pf[k] = crate::alchemy_pitch::correct(pf[k], hz * bq[k], c.pitchc.rule, pw);
                        }
                    }
                    // the Analyzed formant filter: the analysed shape put back on the partials
                    if form {
                        let coef = c.ana.coef(n as f32 / rate);
                        let lookup = |f: f32, r: u8| c.ana.lookup_hz(f, hz / lg_dsp::midi_hz(r as f32));
                        let mut ts_buf = [0.0f32; 4];
                        let ts_len = md::times_buf(parts, mm, at, &mut ts_buf);
                        let ts = &ts_buf[..ts_len];
                        for k in 0..used {
                            let g = md::formant_gain(parts, ts, &lookup, pf[k]).unwrap_or(1.0);
                            st.fg[k] = if st.fg[k] < 0.0 { g } else { st.fg[k] + (g - st.fg[k]) * coef };
                            pa[k] *= st.fg[k];
                        }
                    }
                    if st.ps.lock_phase && st.ps.t <= n as f32 / rate * 1.5 {
                        st.ph = [0.0; NP];
                    }
                    let noise_mode = spectral && c.part.noise_mode;
                    let (shape, sym) = (if c.part.complex { c.part.shape } else { 0 }, c.part.sym);
                    let any_shape = c.part.complex || (c.part.sym - 0.5).abs() > 1e-3;
                    // the spectral element by inverse FFT (sine partials only: Complex shapes
                    // stay on the oscillators)
                    let ifft = paths.spectral_ifft && spectral && !any_shape;
                    st.nf.set((800.0 + 2500.0 * pos).min(rate * 0.4), 0.8, rate);
                    // the old renderer's breath noise; spectral data played by inverse FFT is
                    // all that plays (the built-in banks keep it)
                    let noise_amt = if spectral && !(ifft && has && is_spec) { 0.15 * vol } else { 0.0 };
                    bl[..n].fill(0.0);
                    br[..n].fill(0.0);
                    if ifft {
                        use crate::alchemy_osc::IPart;
                        // analysed data: the bins around a spectral peak that play its frequency
                        // are one tone seen through several bins; they take the peak's phase
                        // (phase locking), so a harmonic handed from bin to bin in a vibrato or
                        // glide stays one coherent line; their levels keep the group's power
                        if has && is_spec && !noise_mode {
                            crate::alchemy_osc::lock_peaks(used, &mut pa, &mut pf, &noisy, &mut st.ph);
                        }
                        let mut ip = [IPart::default(); NP];
                        let mut m = 0;
                        for k in 0..used {
                            if pa[k] > 2e-4 {
                                let pn = (c.pan + pp[k] + dpan[k]).clamp(-1.0, 1.0);
                                let a = pa[k] * vol;
                                ip[m] = IPart { k, inc: pf[k] / rate, l: a * (1.0 - pn).sqrt(), r: a * (1.0 + pn).sqrt(), noise: noisy[k] };
                                m += 1;
                            }
                        }
                        st.ifft.render(rate, n, &ip[..m], &st.ph, noise_mode, &mut bl[..n], &mut br[..n]);
                        for p in &ip[..m] {
                            let q = st.ph[p.k] + (p.inc * n as f32).fract();
                            st.ph[p.k] = q - q.floor();
                        }
                        st.ps.primed = false;
                    } else {
                    if spectral {
                        st.ifft.idle();
                    }
                    // magic circle: levels ramp from the last block's (partials fading out play
                    // one more block down to silence); the table loop steps them
                    let ramp = paths.magic_circle;
                    let primed = ramp && st.ps.primed;
                    let scan = if primed { used.max(st.ps.prev_n) } else { used };
                    use crate::alchemy_osc::MPart;
                    let mut mp = [MPart::default(); NP];
                    let mut shaped = [false; NP];
                    let mut np = 0;
                    for k in 0..scan {
                        let live = pa[k] > 2e-4;
                        let was = primed && (st.ps.prev[0][k] > 0.0 || st.ps.prev[1][k] > 0.0);
                        if !live && !(was && pf[k] > 0.0 && pf[k] < rate * 0.45) {
                            continue;
                        }
                        let (l1, r1) = if live {
                            // Noise: each bin's level jumps about (filtered-noise-like bands)
                            let nz = if noise_mode { 0.2 + 1.6 * self.rng.unit() } else { 1.0 };
                            let pn = (c.pan + pp[k] + dpan[k]).clamp(-1.0, 1.0);
                            (pa[k] * vol * nz * (1.0 - pn).sqrt(), pa[k] * vol * nz * (1.0 + pn).sqrt())
                        } else {
                            (0.0, 0.0)
                        };
                        let (l0, r0) = if primed { (st.ps.prev[0][k], st.ps.prev[1][k]) } else { (l1, r1) };
                        mp[np] = MPart { k, inc: pf[k] / rate, l0, l1, r0, r1 };
                        shaped[np] = any_shape && pf[k] * 8.0 < rate * 0.45;
                        np += 1;
                    }
                    if ramp {
                        // sines on the magic circle, shapes (at this block's level) as before
                        let mut sines = [MPart::default(); NP];
                        let mut ns = 0;
                        for j in 0..np {
                            if shaped[j] {
                                let p = mp[j];
                                let mut ph = st.ph[p.k];
                                for i in 0..n {
                                    let w = crate::alchemy_partials::shape_at(shape, ph, sym);
                                    bl[i] += p.l1 * w;
                                    br[i] += p.r1 * w;
                                    let q = ph + p.inc;
                                    ph = if q >= 1.0 { q - 1.0 } else { q };
                                }
                                st.ph[p.k] = ph;
                            } else {
                                sines[ns] = mp[j];
                                ns += 1;
                            }
                        }
                        crate::alchemy_osc::magic_bank(n, &sines[..ns], &mut st.ph, &mut bl[..n], &mut br[..n]);
                        if !st.ps.primed {
                            st.ps.prev = [[0.0; NP]; 2];
                        }
                        let mut top = 0;
                        for p in &mp[..np] {
                            st.ps.prev[0][p.k] = p.l1;
                            st.ps.prev[1][p.k] = p.r1;
                            if p.l1 > 0.0 || p.r1 > 0.0 {
                                top = p.k + 1;
                            }
                        }
                        st.ps.prev_n = top;
                        st.ps.primed = true;
                    } else {
                        st.ps.primed = false;
                        // a partial at a time through the block (its phase stays in a register),
                        // summed in the same order as sample by sample
                        for j in 0..np {
                            let p = mp[j];
                            let (al, ar, inc, k) = (p.l1, p.r1, p.inc, p.k);
                            let mut ph = st.ph[k];
                            if shaped[j] {
                                for i in 0..n {
                                    let w = crate::alchemy_partials::shape_at(shape, ph, sym);
                                    bl[i] += al * w;
                                    br[i] += ar * w;
                                    let p = ph + inc;
                                    ph = if p >= 1.0 { p - 1.0 } else { p };
                                }
                            } else {
                                for i in 0..n {
                                    let w = dsp::sin_cycles(ph);
                                    bl[i] += al * w;
                                    br[i] += ar * w;
                                    let p = ph + inc;
                                    ph = if p >= 1.0 { p - 1.0 } else { p };
                                }
                            }
                            st.ph[k] = ph;
                        }
                    }
                    }
                    if noise_amt > 0.0 {
                        for i in 0..n {
                            let z = st.nf.run(self.rng.bipolar()) * noise_amt;
                            bl[i] += z * pl;
                            br[i] += z * pr;
                        }
                    }
                    if pass == 1 {
                        std::mem::swap(&mut st.ps, &mut st.ps2);
                        std::mem::swap(&mut st.ph, &mut st.ph2);
                        std::mem::swap(&mut st.fg, &mut st.fg2);
                        for i in 0..n {
                            bl[i] += first.0[i];
                            br[i] += first.1[i];
                        }
                    }
                  }
                }
                Kind::Granular => {
                    let (buf, root): (&[f32], f32) = match &self.sample {
                        Some(s) => (&s.0, s.1),
                        None => (&b.grain, GRAIN_ROOT),
                    };
                    let len = buf.len() as f32;
                    if len < 1000.0 {
                        continue 'src;
                    }
                    let gc = &c.gran;
                    // Size and Density: a new grain every Size / Density; Sync: one every period
                    // of the note (grains two source periods long), Formant Shift the read speed
                    let (every, glen, ratio) = if gc.sync {
                        (rate / hz, 2.0 * rate / root, dsp::semis(gc.formant))
                    } else {
                        let gl = gc.size_ms / 1000.0 * rate;
                        (gl / gc.density.max(0.1), gl, hz / root)
                    };
                    let stereo = c.play.stereo;
                    let gn = vol * gc.vol * 0.5 / (glen / every).max(1.0).sqrt();
                    for i in 0..n {
                        st.gnext -= 1.0;
                        if st.gnext <= 0.0 {
                            st.gnext += every;
                            // a grain per tap: later taps delayed, spaced, pitched and quieter
                            for tap in 0..gc.taps.clamp(1, 8) {
                                if let Some(g) = st.grains.iter_mut().find(|g| g.age >= g.len) {
                                    let jit = self.rng.bipolar() * gc.rtime * glen;
                                    let p = (st.gpos + tap as f32 * gc.spacing).rem_euclid(1.0);
                                    let tr = if tap > 0 { dsp::semis(gc.interval * tap as f32) } else { 1.0 };
                                    let mut pan = 0.0;
                                    if stereo {
                                        pan = self.rng.bipolar() * gc.rpan + if tap % 2 == 1 { gc.st_offset } else { -gc.st_offset } * (tap > 0) as u8 as f32;
                                    }
                                    *g = Grain {
                                        pos: (p * (len - glen * ratio * tr - 4.0).max(1.0) + jit).clamp(0.0, len - 2.0),
                                        inc: ratio * tr,
                                        age: -(tap as f32 * gc.tap_delay * rate),
                                        len: glen,
                                        pan: pan.clamp(-1.0, 1.0),
                                        gain: crate::alchemy_gran::TAP_VOL[tap as usize],
                                    };
                                }
                            }
                        }
                        let mut sl = 0.0;
                        let mut sr = 0.0;
                        for g in &mut st.grains {
                            if g.age >= g.len {
                                continue;
                            }
                            if g.age < 0.0 {
                                g.age += 1.0;
                                continue;
                            }
                            let w = crate::alchemy_gran::window(gc.shape, g.age / g.len) * g.gain;
                            let ip = g.pos as usize;
                            let fr = g.pos - ip as f32;
                            let a = buf[ip.min(buf.len() - 2)];
                            let bb = buf[(ip + 1).min(buf.len() - 1)];
                            let x = (a + (bb - a) * fr) * w;
                            sl += x * (1.0 - g.pan);
                            sr += x * (1.0 + g.pan);
                            g.pos += g.inc;
                            g.age += 1.0;
                        }
                        bl[i] = sl * gn * pl;
                        br[i] = sr * gn * pr;
                    }
                    // the position moves with Speed and goes by the Loop Mode; a trip round the
                    // loop starts the taps over
                    let (np, nd, wrapped) = gloop::step(st.gpos, st.gdir, c.speed * tempo_k(&c, sh) * n as f32 / rate * 0.2, c.play.mode, c.play.ls, c.play.le, held);
                    st.gpos = np;
                    st.gdir = nd;
                    if wrapped {
                        st.gnext = 0.0;
                        for g in st.grains.iter_mut().filter(|g| g.age < 0.0) {
                            g.age = g.len;
                        }
                    }
                }
                Kind::Off => {
                    bl[..n].fill(0.0);
                    br[..n].fill(0.0);
                }
            }
            if ne > 1 {
                for i in 0..n {
                    accl[i] += bl[i];
                    accr[i] += br[i];
                }
            }
            }
            if ne > 1 {
                bl[..n].copy_from_slice(&accl[..n]);
                br[..n].copy_from_slice(&accr[..n]);
            }
            // the Sampler element: the zones the note started (Release groups' zones go past
            // the amplitude envelope, so they sound after the key is let go)
            if c.samp
                && let Some(zd) = self.zdoc.clone()
            {
                let src = &zd.src[si];
                for p in self.zp[si].iter_mut().filter(|p| p.on) {
                    let Some(z) = src.zone(p.group as usize, p.zone as usize) else {
                        p.on = false;
                        continue;
                    };
                    let Some(a) = z.audio.as_ref() else {
                        p.on = false;
                        continue;
                    };
                    let inc = (hz / lg_dsp::midi_hz(z.key as f32) * dsp::semis(z.coarse + z.fine / 100.0) * a.rate / rate) as f64;
                    let zpan = (c.pan + z.pan).clamp(-1.0, 1.0);
                    let (gl, gr) = if c.play.stereo && a.ch.len() > 1 {
                        ((1.0 - zpan).min(1.0), (1.0 + zpan).min(1.0))
                    } else {
                        ((1.0 - zpan).sqrt(), (1.0 + zpan).sqrt())
                    };
                    let g = vol * c.samp_vol * lg_dsp::db_to_gain(z.vol_db) * p.gain;
                    for i in 0..n {
                        if !p.on {
                            break;
                        }
                        let (x, y) = p.next(z, &c.play, self.held, inc);
                        let f = p.fade;
                        p.fade = (p.fade + p.fade_step).clamp(0.0, 1.0);
                        if p.fade_step < 0.0 && p.fade <= 0.0 {
                            p.on = false;
                        }
                        if p.release {
                            self.zr[i].0 += x * g * f * gl;
                            self.zr[i].1 += y * g * f * gr;
                        } else {
                            bl[i] += x * g * f * gl;
                            br[i] += y * g * f * gr;
                        }
                    }
                }
            }
            if c.noise && c.noise_vol > 0.0 {
                // the noise oscillator: white, pink or brown, through its Low Cut and High Cut
                // (together a band-pass)
                let (lo, hi) = (c.noise_lo > 20.5, c.noise_hi < 19_900.0);
                if lo {
                    for f in &mut st.nlo {
                        f.lowpass_hz(c.noise_lo, rate);
                    }
                }
                if hi {
                    for f in &mut st.nhi {
                        f.lowpass_hz(c.noise_hi, rate);
                    }
                }
                let g = 0.1 * vol * c.noise_vol;
                for i in 0..n {
                    let w = self.rng.bipolar();
                    let mut x = match c.noise_type {
                        1 => {
                            let b = &mut st.pink;
                            b[0] = 0.99765 * b[0] + w * 0.099_046;
                            b[1] = 0.963 * b[1] + w * 0.296_516_4;
                            b[2] = 0.57 * b[2] + w * 1.052_691_3;
                            (b[0] + b[1] + b[2] + w * 0.1848) * 0.25
                        }
                        2 => {
                            st.brown = (st.brown + 0.02 * w) / 1.02;
                            st.brown * 3.5
                        }
                        _ => w,
                    };
                    if lo {
                        x = st.nlo[0].hp(x);
                        x = st.nlo[1].hp(x);
                    }
                    if hi {
                        x = st.nhi[0].lp(x);
                        x = st.nhi[1].lp(x);
                    }
                    bl[i] += x * g * pl;
                    br[i] += x * g * pr;
                }
            }
            // the source filters: 1 → 2 → 3 in series, or side by side
            let nf = filt_on.iter().filter(|x| **x).count();
            if nf > 0 {
                for i in 0..n {
                    let (xl, xr) = (bl[i], br[i]);
                    let (mut yl, mut yr) = (xl, xr);
                    if c.sf_par {
                        let (mut sl, mut sr) = (0.0, 0.0);
                        for k in 0..3 {
                            if filt_on[k] {
                                sl += st.sf[k][0].run(xl);
                                sr += st.sf[k][1].run(xr);
                            }
                        }
                        yl = sl / nf as f32;
                        yr = sr / nf as f32;
                    } else {
                        for k in 0..3 {
                            if filt_on[k] {
                                yl = st.sf[k][0].run(yl);
                                yr = st.sf[k][1].run(yr);
                            }
                        }
                    }
                    bl[i] = yl;
                    br[i] = yr;
                }
            }
            let mut pk = 0.0f32;
            // the Send: F1/F2 balance, or a main filter and an effects rack (bypassing the filters)
            let k = c.route.clamp(0.0, 1.0);
            let (w1, w2, rack) = match c.send {
                0 => (1.0 - k, k, None),
                1..=4 => (1.0 - k, 0.0, Some(c.send as usize - 1)),
                _ => (0.0, 1.0 - k, Some(c.send as usize - 5)),
            };
            for i in 0..n {
                pk = pk.max(bl[i].abs()).max(br[i].abs());
                if w1 > 0.0 {
                    self_mix_add(&mut self.mix, i, bl[i] * w1, br[i] * w1);
                }
                if w2 > 0.0 {
                    self_mix_add(&mut self.mix2, i, bl[i] * w2, br[i] * w2);
                }
            }
            if let Some(rk) = rack.filter(|_| k > 0.0) {
                for i in 0..n {
                    self_mix_add(&mut self.rk_raw[rk], i, bl[i] * k, br[i] * k);
                }
                self.rk_used[rk] = true;
            }
            self.lv[si] = pk;
        }
        let vel_g = 1.0 - sh.vel_sens + sh.vel_sens * self.vel * self.vel;
        let mut peak = 0.0f32;
        let (mut f1p, mut f2p) = (0.0f32, 0.0f32);
        let pan = (sh.pan + self.npan).clamp(-1.0, 1.0);
        let (pl, pr) = ((1.0 - pan).sqrt() * std::f32::consts::SQRT_2, (1.0 + pan).sqrt() * std::f32::consts::SQRT_2);
        let (pl, pr) = (pl.min(1.0), pr.min(1.0));
        for i in 0..n {
            let (mut xl, mut xr) = self.mix[i];
            let (bl2, br2) = self.mix2[i];
            self.mix[i] = (0.0, 0.0);
            self.mix2[i] = (0.0, 0.0);
            if sh.m_on {
                xl = self.mf[0].run(xl);
                xr = self.mf[1].run(xr);
            }
            f1p = f1p.max(xl.abs());
            // filter 1's FX share goes to the effects; the rest goes on: in series (Par/Ser
            // 100 %) into filter 2, in parallel (0 %) to the outputs
            let (e1l, e1r) = (xl * sh.m_fx, xr * sh.m_fx);
            let (m1l, m1r) = (xl - e1l, xr - e1r);
            let (il, ir) = (bl2 + m1l * sh.par, br2 + m1r * sh.par);
            let (yl, yr) = if sh.f2_on { (self.f2[0].run(il), self.f2[1].run(ir)) } else { (il, ir) };
            f2p = f2p.max(yl.abs());
            let (e2l, e2r) = (yl * sh.f2_fx, yr * sh.f2_fx);
            // each filter's FX share goes to its rack (Main: the voice's output)
            xl = 0.0;
            xr = 0.0;
            for (rk, el, er) in [(sh.m_rack, e1l, e1r), (sh.f2_rack, e2l, e2r)] {
                if rk == 0 {
                    xl += el;
                    xr += er;
                } else {
                    self_mix_add(&mut self.rk_raw[rk as usize - 1], i, el, er);
                    self.rk_used[rk as usize - 1] = true;
                }
            }
            let dl = m1l * (1.0 - sh.par) + yl - e2l;
            let dr = m1r * (1.0 - sh.par) + yr - e2r;
            self.fenv.next();
            let mut g = self.amp.next() * vel_g * 0.65 * sh.vol;
            if self.killing {
                g *= self.fade.next();
            }
            let (zl, zr) = std::mem::take(&mut self.zr[i]);
            let gz = vel_g * 0.65 * sh.vol * if self.killing { self.fade.gain } else { 1.0 };
            let yl = xl * g * pl + zl * gz * pl;
            let yr = xr * g * pr + zr * gz * pr;
            self.dry[i] = (dl * g * pl, dr * g * pr);
            for k in 0..4 {
                if self.rk_used[k] {
                    let (a, b) = self.rk_raw[k][i];
                    self.rk[k][i] = (a * g * pl, b * g * pr);
                    self.rk_raw[k][i] = (0.0, 0.0);
                }
            }
            peak = peak.max(yl.abs()).max(self.dry[i].0.abs());
            l[i] += yl;
            r[i] += yr;
        }
        self.dry_n = n;
        self.level = peak;
        self.age += n as f32 / rate;
        self.lv[4] = f1p;
        self.lv[5] = f2p;
        let rel = self.zp.iter().flatten().any(|p| p.on && p.release);
        if (self.amp.idle() && !rel) || (self.killing && self.fade.gain <= 0.0) {
            self.on = false;
        }
    }
    fn active(&self) -> bool {
        self.on
    }
    fn level(&self) -> f32 {
        self.level
    }
}

/// A VA unison oscillator's detune (semitones) and pan (-1 … 1), oscillator `u` of `n`.
/// Wide unison: 1 centred, 2 hard left / right, 3 centre + hard left / right, 4 or more
/// alternately hard left and right (an odd one centred), detune spread linearly up to ±2
/// semitones at 100 % (±1 at 50 %). The older mode: ±0.3 semitones, spread across the field.
pub fn unison_spread(wide: bool, u: usize, n: usize, detune: f32) -> (f32, f32) {
    if n <= 1 {
        return (0.0, 0.0);
    }
    let lin = u as f32 / (n - 1) as f32 * 2.0 - 1.0;
    if !wide {
        return (lin * 0.5 * detune * 0.6, lin * 0.95);
    }
    let pan = if n % 2 == 1 {
        if u == 0 { 0.0 } else if u % 2 == 1 { -1.0 } else { 1.0 }
    } else if u % 2 == 0 {
        -1.0
    } else {
        1.0
    };
    (lin * 2.0 * detune, pan)
}

#[inline]
fn self_mix_add(mix: &mut [(f32, f32); CHUNK], i: usize, a: f32, b: f32) {
    mix[i].0 += a;
    mix[i].1 += b;
}

/// Sample Tempo set: the playback speed follows the project tempo relative to the file's.
fn tempo_k(c: &SourceCfg, sh: &AlchShared) -> f32 {
    if c.stempo >= 5.0 { sh.bpm / c.stempo } else { 1.0 }
}

/// Morph section: MORPH + (0 mode, 1 Elements, 2 group, 3 Auto Gain, 4 Fixed Pitch, 5 Auto Align,
/// 6–7 Pitch X / Y); Morph All X / Y are Logic's ids 75–76, the element knobs 77–84.
pub const MORPH: u32 = 14800;
/// Each source's Keyscale and Wait.
pub const KEYSCALE: u32 = 14810;
pub const WAIT: u32 = 14814;
/// Each source's Sample Tempo (0 Off, else 5–990 BPM: playback speed follows the project tempo
/// against it).
pub const SAMPLE_TEMPO: u32 = 14830;
pub const KEYSCALES: &[&str] = &["Key+PBend", "Key", "Off"];
pub const MORPH_MODES: &[&str] = &["Off", "XFade XY", "XFade Linear", "Morph XY", "Morph Linear"];
pub const MORPH_GROUPS: &[&str] = &["A-B", "C-D", "A-B-C-D"];

/// The four sources' weights at (x, y) for a morph mode and group.
pub fn morph_weights(mode: u8, group: u8, x: f32, y: f32) -> [f32; 4] {
    let (x, y) = (x.clamp(0.0, 1.0), y.clamp(0.0, 1.0));
    match mode {
        1 | 3 => [(1.0 - x) * (1.0 - y), x * (1.0 - y), (1.0 - x) * y, x * y],
        2 | 4 => {
            let g = if mode == 2 { 2 } else { group };
            match g {
                0 => [1.0 - x, x, 0.0, 0.0],
                1 => [0.0, 0.0, 1.0 - x, x],
                _ => {
                    let t = x * 3.0;
                    let k = (t.floor() as usize).min(2);
                    let f = t - k as f32;
                    let mut w = [0.0; 4];
                    w[k] = 1.0 - f;
                    w[k + 1] = f;
                    w
                }
            }
        }
        _ => [1.0; 4],
    }
}

/// Crossfades the sources' levels, or morphs them into one source (interpolated settings, per
/// element when Elements is on: Additive/VA, Spectral/Granular, Pitch, Formant).
fn morph(sh: &mut AlchShared, p: &dyn Fn(u32) -> f32) {
    let mode = p(MORPH).round().clamp(0.0, 4.0) as u8;
    if mode == 0 {
        return;
    }
    let group = p(MORPH + 2).round().clamp(0.0, 2.0) as u8;
    let on: [bool; 4] = [0, 1, 2, 3].map(|s| sh.src[s].kind != Kind::Off);
    let norm = |mut w: [f32; 4]| {
        for s in 0..4 {
            if !on[s] {
                w[s] = 0.0;
            }
        }
        let t: f32 = w.iter().sum();
        if t > 1e-6 {
            for x in &mut w {
                *x /= t;
            }
        }
        w
    };
    let all = morph_weights(mode, group, p(75), p(76));
    if mode <= 2 {
        let w = if p(MORPH + 3) >= 0.5 { norm(all) } else { all };
        for s in 0..4 {
            sh.src[s].vol *= w[s];
        }
        return;
    }
    let elements = p(MORPH + 1) >= 0.5;
    let wsel = |xid: u32, yid: u32| if elements { norm(morph_weights(mode, group, p(xid), p(yid))) } else { norm(all) };
    let (w_add, w_spec, w_pitch, w_form) = (wsel(79, 80), wsel(81, 82), wsel(MORPH + 6, MORPH + 7), wsel(83, 84));
    let w_all = norm(all);
    let dom = (0..4).max_by(|&a, &b| w_all[a].total_cmp(&w_all[b])).unwrap_or(0);
    if !on[dom] {
        return;
    }
    let src = sh.src;
    let mix = |w: &[f32; 4], f: &dyn Fn(&SourceCfg) -> f32| -> f32 { (0..4).map(|s| w[s] * f(&src[s])).sum() };
    let mut m = src[dom];
    let w_el = match m.kind {
        Kind::Spectral | Kind::Granular => w_spec,
        _ => w_add,
    };
    m.vol = mix(&w_all, &|c| c.vol);
    m.pan = mix(&w_all, &|c| c.pan);
    // pitch glides between the sources' tunings (Fixed Pitch keeps the root)
    m.semis = if p(MORPH + 4) >= 0.5 { 0.0 } else { mix(&w_pitch, &|c| c.semis) };
    m.position = mix(&w_el, &|c| c.position);
    m.speed = mix(&w_el, &|c| c.speed);
    m.density = mix(&w_el, &|c| c.density);
    m.va_sym = mix(&w_add, &|c| c.va_sym);
    m.va_detune = mix(&w_add, &|c| c.va_detune);
    m.va_sync = mix(&w_add, &|c| c.va_sync);
    m.va_num = mix(&w_add, &|c| c.va_num as f32).round().max(1.0) as usize;
    m.route = mix(&w_all, &|c| c.route);
    // the formant knob also morphs the source filters' knobs
    for k in 0..3 {
        m.sf[k].1 = mix(&w_form, &|c| c.sf[k].1);
        m.sf[k].2 = mix(&w_form, &|c| c.sf[k].2);
        m.sf[k].3 = mix(&w_form, &|c| c.sf[k].3);
    }
    m.part.fm_shift = mix(&w_form, &|c| c.part.fm_shift);
    m.part.fm_size = mix(&w_form, &|c| c.part.fm_size);
    m.part.fm_select = mix(&w_form, &|c| c.part.fm_select);
    // the Spectral / Granular knob morphs the granular settings and the sampler's position
    m.gran.size_ms = mix(&w_spec, &|c| c.gran.size_ms);
    m.gran.density = mix(&w_spec, &|c| c.gran.density);
    m.gran.rtime = mix(&w_spec, &|c| c.gran.rtime);
    m.gran.rpan = mix(&w_spec, &|c| c.gran.rpan);
    m.gran.formant = mix(&w_spec, &|c| c.gran.formant);
    m.gran.interval = mix(&w_spec, &|c| c.gran.interval);
    m.gran.tap_delay = mix(&w_spec, &|c| c.gran.tap_delay);
    m.gran.spacing = mix(&w_spec, &|c| c.gran.spacing);
    m.gran.st_offset = mix(&w_spec, &|c| c.gran.st_offset);
    m.gran.vol = mix(&w_spec, &|c| c.gran.vol);
    m.gran.taps = mix(&w_spec, &|c| c.gran.taps as f32).round().clamp(1.0, 8.0) as u8;
    m.play.position = mix(&w_spec, &|c| c.play.position);
    m.samp_vol = mix(&w_spec, &|c| c.samp_vol);
    m.part.pvar = mix(&w_add, &|c| c.part.pvar);
    m.part.sym = mix(&w_add, &|c| c.part.sym);
    let w_env = wsel(MORPH + 8, MORPH + 9);
    sh.mw = Some(MorphW { add: w_add, spec: w_spec, form: w_form, env: w_env, pitch: w_pitch });
    sh.src = [m, SourceCfg::default(), SourceCfg::default(), SourceCfg::default()];
}

/// Each source's F1/F2 knob (A–D), and the Name bar's Limiter.
pub const ROUTE_F2: u32 = 14610;
pub const LIMITER: u32 = 14614;
/// The Name bar's Quality menu (Logic's Controls id 726): the voices' processing resolution.
pub const QUALITY: u32 = 726;
pub const QUALITIES: &[&str] = &["Good", "Great", "Best"];
/// Each source's filter switches, types 2–3, drives and Ser/Par: SRC_FILT + source × 16 + (0–2 on,
/// 3–4 type of filter 2–3, 5–7 drive, 8 parallel).
pub const SRC_FILT: u32 = 14620;

/// Perform section values: 8 knobs, 4 XY axes, 4 envelope values.
pub const PERFORM_IDS: [u32; 16] = [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16];

pub struct Alchemy {
    params: Params,
    poly: Poly<AlchVoice>,
    ch: Channel,
    sh: AlchShared,
    rate: f32,
    lfo1: Lfo,
    lfo2: Lfo,
    rng: Rng,
    delay: [Delay; 2],
    room: Room,
    /// Whether the Transform pad (its eight snapshots, in parameters SNAPV…) drives the Perform
    /// section, and the pad's glide to a keyswitched snapshot (target x, y, seconds left).
    transform: bool,
    pad_to: Option<(f32, f32, f32)>,
    /// Keys that switched snapshots (not played).
    switch_keys: u128,
    defaults: [f32; 16],
    sample: Option<Arc<(Vec<f32>, f32)>>,
    pub name: String,
    /// The Arpeggiator, MSEG and effects rack (alchemy_extra).
    pub extra: crate::alchemy_extra::Extras,
    base_cut: f32,
    base_tune: f32,
    /// The settings before the modulation rack and MSEG move them (each block starts from it).
    base_sh: AlchShared,
    /// The modulation section (alchemy_mod): settings, instrument-wide state, what's in use.
    pub mods: crate::alchemy_mod::ModCfg,
    pub mg: crate::alchemy_mod::ModGlobal,
    used: crate::alchemy_mod::Used,
    /// Perform values now (after the Transform pad).
    pf: [f32; 16],
    /// An AHDSR (per voice) on Master Vol: it shapes the voices instead of the Perform envelope.
    amp_from: Option<usize>,
    bpm: f32,
    side: f32,
    limiter: bool,
    /// The arpeggiator (alchemy_arp).
    pub arp_cfg: crate::alchemy_arp::ArpCfg,
    pub arp: crate::alchemy_arp::Arp,
    /// Per-source arpeggiators A–D, which one the arpeggiator page shows (0 All) and each one's
    /// last playhead / Arp Mod values.
    sarps: Box<[sarp::SArp; 4]>,
    arp_sel: usize,
    /// A Perform envelope knob / AHDSR 1 link is being carried over (alchemy_envlink).
    linking: bool,
    phs: [f32; 4],
    ams: [[f32; 2]; 4],
    playing: bool,
    /// The effects racks (alchemy_fx).
    pub racks: crate::alchemy_fx::Racks,
    /// The keys down (pitch, velocity; oldest first), the note last played (glides start
    /// there) and, with Num 1, the note sounding.
    keys: [(u8, u8); 32],
    nkeys: usize,
    last: f32,
    sounding: Option<u8>,
    /// The sample zones (alchemy_zones), the rules' state and the zones auditioned from the
    /// source edit window (straight to the outputs: source, increment, gain, player).
    zdoc: Option<Arc<crate::alchemy_zones::ZoneDoc>>,
    pub zst: crate::alchemy_zones::ZState,
    preview: Vec<(usize, f64, f32, bool, crate::alchemy_zones::Player)>,
}

#[path = "alchemy_sarp.rs"]
mod sarp;
#[path = "alchemy_gloop.rs"]
pub mod gloop;
#[path = "alchemy_voices.rs"]
pub mod voices;
#[path = "alchemy_envlink.rs"]
pub mod envlink;

/// A per-source arpeggiator knob (the shared pattern bank isn't).
fn aa_is_sarp(id: u32) -> bool {
    id == crate::alchemy_arp::ARP_SEL || crate::alchemy_arp::split_id(id).is_some()
}

/// Every parameter: Logic's Alchemy ids, then the Arpeggiator / MSEG / effects pages'.
pub fn all_params() -> &'static [Param] {
    static P: std::sync::OnceLock<Vec<Param>> = std::sync::OnceLock::new();
    P.get_or_init(|| {
        let mut v = PARAMS.to_vec();
        v.extend(crate::alchemy_extra::params());
        v.extend(crate::alchemy_mod::params());
        for (k, n) in ["F1/F2 A", "F1/F2 B", "F1/F2 C", "F1/F2 D"].iter().enumerate() {
            v.push(Param::new(ROUTE_F2 + k as u32, n, 0.0, 1.0, 0.0, Unit::Ratio));
        }
        v.push(Param::new(LIMITER, "Limiter", 0.0, 1.0, 1.0, Unit::OnOff));
        v.push(Param::menu(QUALITY, "Quality", QUALITIES, 1.0));
        v.extend(crate::alchemy_zones::params());
        v.extend(crate::alchemy_gran::params());
        v.extend(crate::alchemy_pitch::params());
        v.extend(crate::alchemy_partials::params());
        v.extend(crate::alchemy_formant::params());
        v.extend(crate::alchemy_arp::params());
        v.extend(crate::alchemy_names::params());
        v.extend(voices::params());
        v.extend(crate::alchemy_fx::params());
        v.push(Param::menu(MORPH, "Morph Mode", MORPH_MODES, 0.0));
        for (s, l) in ["A", "B", "C", "D"].iter().enumerate() {
            let leak = |x: String| -> &'static str { Box::leak(x.into_boxed_str()) };
            v.push(Param::menu(KEYSCALE + s as u32, leak(format!("Keyscale {l}")), KEYSCALES, 0.0));
            v.push(Param::new(WAIT + s as u32, leak(format!("Wait {l}")), 0.0, 2.0, 0.0, Unit::Seconds));
        }
        for k in 0..8usize {
            let leak = |x: String| -> &'static str { Box::leak(x.into_boxed_str()) };
            for (i, q) in PARAMS.iter().filter(|q| (1..=16).contains(&q.id)).enumerate() {
                v.push(Param::new(snapv(k, i), leak(format!("Snapshot {} {}", k + 1, q.name)), 0.0, 1.0, q.default, Unit::Ratio).hide());
            }
            v.push(Param::new(SNAPVOL + k as u32, leak(format!("Snap Vol {}", k + 1)), -24.0, 12.0, 0.0, Unit::Db).hide());
        }
        v.push(Param::new(SNAP_UPDATE, "Snapshot Update", 0.0, 1.0, 1.0, Unit::OnOff));
        for (i, q) in PARAMS.iter().filter(|q| (1..=16).contains(&q.id)).enumerate() {
            let leak = |x: String| -> &'static str { Box::leak(x.into_boxed_str()) };
            v.push(Param::new(SNAP_LOCK + i as u32, leak(format!("Lock {}", q.name)), 0.0, 1.0, 0.0, Unit::OnOff).hide());
        }
        v.push(Param::menu(SNAP_OCTAVE, "Transform Octave", SNAP_OCTAVES, 0.0));
        v.push(Param::new(SNAP_RATE, "Transform Rate", 0.0, 5.0, 0.0, Unit::Seconds));
        v.push(Param::menu(SNAP_WHEEL, "ModWheel", wheel_targets(), 7.0)); // Control 7 by default
        v.push(Param::menu(MONO_MODE, "MIDI Mono Mode", MONO_MODES, 0.0));
        v.push(Param::new(MONO_BEND, "Mono Mode Bend Range", 0.0, 96.0, 48.0, Unit::Semitones));
        v.push(Param::menu(VOICE, "Voice Priority", PRIORITIES, 0.0));
        v.push(Param::menu(VOICE + 1, "Glide Mode", GLIDE_MODES, 0.0));
        v.push(Param::new(VOICE + 2, "Wide Unison", 0.0, 1.0, 0.0, Unit::OnOff));
        for (s, l) in ["A", "B", "C", "D"].iter().enumerate() {
            let leak = |x: String| -> &'static str { Box::leak(x.into_boxed_str()) };
            let s = s as u32;
            v.push(Param::menu(NOISE + s, leak(format!("Noise Type {l}")), NOISE_TYPES, 0.0));
            v.push(Param::new(NOISE + 4 + s, leak(format!("Noise Vol {l}")), 0.0, 1.0, 1.0, Unit::Ratio));
            v.push(Param::new(NOISE + 8 + s, leak(format!("Noise Low Cut {l}")), 0.0, 1.0, 0.0, Unit::Ratio));
            v.push(Param::new(NOISE + 12 + s, leak(format!("Noise High Cut {l}")), 0.0, 1.0, 1.0, Unit::Ratio));
        }
        v.push(Param::new(MORPH + 1, "Morph Elements", 0.0, 1.0, 0.0, Unit::OnOff));
        v.push(Param::menu(MORPH + 2, "Morph Group", MORPH_GROUPS, 2.0));
        v.push(Param::new(MORPH + 3, "Auto Gain", 0.0, 1.0, 1.0, Unit::OnOff));
        v.push(Param::new(MORPH + 4, "Fixed Pitch", 0.0, 1.0, 0.0, Unit::OnOff));
        v.push(Param::new(MORPH + 5, "Auto Align", 0.0, 1.0, 1.0, Unit::OnOff));
        v.push(Param::new(MORPH + 6, "Morph Pitch X", 0.0, 1.0, 0.0, Unit::Ratio));
        v.push(Param::new(MORPH + 7, "Morph Pitch Y", 0.0, 1.0, 0.0, Unit::Ratio));
        for (s, l) in ["A", "B", "C", "D"].iter().enumerate() {
            v.push(Param::new(SAMPLE_TEMPO + s as u32, Box::leak(format!("Sample Tempo {l}").into_boxed_str()), 0.0, 990.0, 0.0, Unit::None));
        }
        v.push(Param::new(MORPH + 8, "Morph Envelope X", 0.0, 1.0, 0.0, Unit::Ratio));
        v.push(Param::new(MORPH + 9, "Morph Envelope Y", 0.0, 1.0, 0.0, Unit::Ratio));
        for (s, l) in ["A", "B", "C", "D"].iter().enumerate() {
            let b = SRC_FILT + s as u32 * 16;
            let leak = |x: String| -> &'static str { Box::leak(x.into_boxed_str()) };
            for k in 0..3u32 {
                v.push(Param::new(b + k, leak(format!("Filter {} On {l}", k + 1)), 0.0, 1.0, 0.0, Unit::OnOff));
                v.push(Param::new(b + 5 + k, leak(format!("Filter {} Drive {l}", k + 1)), 0.0, 1.0, 0.0, Unit::Ratio));
            }
            for k in 1..3u32 {
                v.push(Param::menu(b + 2 + k, leak(format!("Filter {} Type {l}", k + 1)), SRC_FILTERS, crate::alchemy_filter::LP12_SMOOTH as f32));
            }
            v.push(Param::new(b + 8, leak(format!("Filter Par {l}")), 0.0, 1.0, 0.0, Unit::OnOff));
        }
        v
    })
    .as_slice()
}

impl Alchemy {
    pub fn new(rate: f32) -> Alchemy {
        dsp::warm_tables();
        crate::alchemy_vawaves::warm();
        crate::alchemy_osc::warm(rate);
        let _ = banks();
        let mut seed = 61;
        let params = Params::new(all_params());
        let mut defaults = [0.0; 16];
        for (k, &id) in PERFORM_IDS.iter().enumerate() {
            defaults[k] = params.get(id);
        }
        let sh0 = AlchShared {
                rate,
                src: [SourceCfg::default(); 4],
                m_cut: 0.6,
                m_res: 0.2,
                m_type: 1,
                m_on: true,
                f2_type: 0,
                m_fx: 1.0,
                f2_fx: 1.0,
                m_rack: 0,
                f2_rack: 0,
                m_drive: 0.0,
                f2_on: false,
                f2_cut: 1.0,
                f2_res: 0.0,
                f2_drive: 0.0,
                par: 0.0,
                env_amt: 0.5,
                amp_env: [0.005, 1.0, 0.7, 0.4],
                filt_env: [0.005, 0.6, 0.3, 0.4],
                vel_sens: 0.85,
                glide: 0.0,
                glide_time: false,
                wide: false,
                retrig: true,
                from: f32::NAN,
                vs: Default::default(),
                sfrom: [f32::NAN; 4],
                chan: 0,
                tune: 0.0,
                lfo1: 0.0,
                lfo2: 0.0,
                character: 0.0,
                vol: 1.0,
                pan: 0.0,
                note_index: 0,
                arp_index: 0,
                speed: 0.0,
                note_pan: 0.0,
                arp_mod: [0.0; 2],
                playhead: 0.0,
                smask: 15,
                origin: 0,
                phs: [0.0; 4],
                ams: [[0.0; 2]; 4],
                zhits: Default::default(),
                zrel: Default::default(),
                zserial: 0,
                mw: None,
                bpm: 120.0,
            };
        let mut a = Alchemy {
            params,
            poly: Poly::new(24, || {
                seed += 23;
                AlchVoice::new(seed)
            }),
            ch: Channel::new(rate),
            sh: sh0,
            rate,
            lfo1: Lfo::default(),
            lfo2: Lfo::default(),
            rng: Rng::new(17),
            delay: [
                Delay::new((rate * 1.0) as usize),
                Delay::new((rate * 1.0) as usize),
            ],
            room: Room::new(rate, 1.0),
            transform: false,
            pad_to: None,
            switch_keys: 0,
            defaults,
            sample: None,
            name: String::new(),
            extra: crate::alchemy_extra::Extras::new(rate),
            base_cut: 0.6,
            base_tune: 0.0,
            base_sh: sh0,
            mods: Default::default(),
            mg: Default::default(),
            used: Default::default(),
            pf: [0.0; 16],
            amp_from: None,
            bpm: 120.0,
            side: 0.0,
            limiter: true,
            arp_cfg: Default::default(),
            arp: Default::default(),
            sarps: sarp::new_set(),
            arp_sel: 0,
            linking: false,
            phs: [0.0; 4],
            ams: [[0.0; 2]; 4],
            playing: false,
            racks: crate::alchemy_fx::Racks::new(rate),
            keys: [(0, 0); 32],
            nkeys: 0,
            last: f32::NAN,
            sounding: None,
            zdoc: None,
            zst: Default::default(),
            preview: Vec::new(),
        };
        a.room.feedback = 0.82;
        let params = &a.params;
        a.mods.read_all(&|i| params.get(i));
        a.used = crate::alchemy_mod::used(&a.mods);
        let params = &a.params;
        a.arp_cfg.read_all(&|i| params.get(i));
        a.read_sarps();
        let params = &a.params;
        a.racks.read_all(&|i| params.get(i));
        a.update();
        a
    }

    fn p(&self, id: u32) -> f32 {
        self.params.get(id)
    }

    /// Perform value k (0..16) after the Transform pad.
    fn perform(&self, k: usize) -> f32 {
        if self.transform && self.p(SNAP_LOCK + k as u32) < 0.5 {
            let w = transform_weights(self.p(17), self.p(18));
            (0..8).map(|i| w[i] * self.p(snapv(i, k))).sum()
        } else {
            self.p(PERFORM_IDS[k])
        }
    }

    /// The Snap Vol at the pad position (dB).
    fn snap_vol(&self) -> f32 {
        let w = transform_weights(self.p(17), self.p(18));
        (0..8).map(|i| w[i] * self.p(SNAPVOL + i as u32)).sum()
    }

    /// The voices' settings from parameter values `p` (the knobs, or the knobs as modulated).
    fn build(p: &dyn Fn(u32) -> f32, pf: &[f32; 16], defaults: &[f32; 16], rate: f32, amp_from: Option<f32>) -> AlchShared {
        let d = |k: usize| pf[k] - defaults[k];
        let mut sh = AlchShared {
            rate,
            src: [SourceCfg::default(); 4],
            m_cut: 0.0,
            m_res: 0.0,
            m_type: 0,
            m_on: true,
            f2_type: 0,
            m_fx: 1.0,
            f2_fx: 1.0,
            m_rack: 0,
            f2_rack: 0,
            m_drive: 0.0,
            f2_on: false,
            f2_cut: 1.0,
            f2_res: 0.0,
            f2_drive: 0.0,
            par: 0.0,
            env_amt: 0.0,
            amp_env: [0.0; 4],
            filt_env: [0.0; 4],
            vel_sens: 0.85,
            glide: 0.0,
            glide_time: false,
            wide: false,
            retrig: true,
            from: f32::NAN,
            vs: voices::Cfg::read(&|i| p(i)),
            sfrom: [f32::NAN; 4],
            chan: 0,
            tune: 0.0,
            lfo1: 0.0,
            lfo2: 0.0,
            character: 0.0,
            vol: 1.0,
            pan: 0.0,
            note_index: 0,
            arp_index: 0,
            speed: 0.0,
            note_pan: 0.0,
            arp_mod: [0.0; 2],
            playhead: 0.0,
            smask: 15,
            origin: 0,
            phs: [0.0; 4],
            ams: [[0.0; 2]; 4],
            zhits: Default::default(),
            zrel: Default::default(),
            zserial: 0,
            mw: None,
            bpm: 120.0,
        };
        let envt = |x: f32, lo: f32, hi: f32| lo * (hi / lo).powf(x.clamp(0.0, 1.0));
        for s in 0..4 {
            let on = p(277 + s as u32) >= 0.5;
            let samp = on && p(crate::alchemy_zones::SAMP_ON + s as u32) >= 0.5;
            let kind = if !on {
                Kind::Off
            } else if p(313 + s as u32) >= 0.5 && !samp {
                Kind::Granular
            } else if p(309 + s as u32) >= 0.5 {
                Kind::Spectral
            } else if p(293 + s as u32) >= 0.5 {
                Kind::Additive
            } else if p(297 + s as u32) >= 0.5 {
                Kind::Va
            } else {
                Kind::Off
            };
            let mut vol = p(19 + s as u32) * p(204 + s as u32);
            let mut semis = p(27 + s as u32) + p(31 + s as u32) / 100.0;
            let mut shape = p(301 + s as u32).round() as u8;
            let mut sym = p(208 + s as u32);
            let mut sync = p(250 + s as u32);
            let mut num = p(220 + s as u32).round() as usize;
            let mut det = p(216 + s as u32);
            // default Perform mapping (as on Logic's default patch): Octave Osc = source B level an
            // octave down, Square/Saw morphs A/C, unison and the B symmetry/sync on the XY pads
            if s == 1 {
                vol *= (0.25 + 0.5 * pf[3]).clamp(0.0, 1.0);
                if pf[3] > 0.5 && kind == Kind::Va && semis == 0.0 {
                    semis = -12.0;
                }
                sym = (sym + (pf[10] - 0.5) * 0.4).clamp(0.05, 0.95);
                sync = (sync + pf[11]).clamp(0.0, 1.0);
            }
            if s == 0 || s == 2 {
                // the Square / Saw knob morphs a Square or Saw source only once it's moved past
                // halfway from its snapshot value (Sine and Triangle sources keep their shape)
                let (x, def) = (pf[7], defaults[7]);
                if shape == 1 || shape == 2 {
                    if x < def * 0.5 {
                        shape = 1;
                    } else if x > def + (1.0 - def) * 0.5 {
                        shape = 2;
                    }
                }
                num = (num as f32 + pf[8] * 3.0).round() as usize;
                det = (det + pf[9] * 0.6).min(1.0);
            }
            shape = shape.min(VA_SHAPES.len() as u8 - 1);
            // the other elements that are on sound with it: Granular with Spectral / Additive
            // and VA, Spectral / Additive with VA
            let (e_gran, e_spec, e_add, e_va) = (on && !samp && p(313 + s as u32) >= 0.5, p(309 + s as u32) >= 0.5, p(293 + s as u32) >= 0.5, p(297 + s as u32) >= 0.5);
            let mut also = [Kind::Off; 2];
            let mut nalso = 0u8;
            if on {
                if kind == Kind::Granular && (e_spec || e_add) {
                    also[nalso as usize] = if e_spec { Kind::Spectral } else { Kind::Additive };
                    nalso += 1;
                }
                if matches!(kind, Kind::Granular | Kind::Spectral | Kind::Additive) && e_va {
                    also[nalso as usize] = Kind::Va;
                    nalso += 1;
                }
            }
            let _ = e_gran;
            sh.src[s] = SourceCfg {
                kind,
                also,
                nalso,
                both: (kind == Kind::Spectral || also[0] == Kind::Spectral) && p(293 + s as u32) >= 0.5,
                noise: p(305 + s as u32) >= 0.5,
                vol,
                pan: p(23 + s as u32),
                semis,
                position: (p(35 + s as u32) + d(0) * 0.5).clamp(0.0, 1.0),
                speed: p(39 + s as u32),
                stempo: p(SAMPLE_TEMPO + s as u32),
                density: p(47 + s as u32),
                gran: crate::alchemy_gran::GranCfg::read(p, s),
                pitchc: crate::alchemy_pitch::PitchCfg::read(p, s),
                va_shape: shape,
                va_sym: sym.clamp(0.05, 0.95), // Sym is effective from 5 to 95 %
                va_detune: det,
                va_num: num.clamp(1, 4),
                va_sync: sync,
                va_phase: p(212 + s as u32),
                noise_type: p(NOISE + s as u32).round().clamp(0.0, 2.0) as u8,
                noise_vol: p(NOISE + 4 + s as u32),
                noise_lo: noise_cut_hz(p(NOISE + 8 + s as u32)),
                noise_hi: noise_cut_hz(p(NOISE + 12 + s as u32)),
                keytrack: true,
                sf: [0usize, 1, 2].map(|k| {
                    let b = SRC_FILT + s as u32 * 16;
                    let ty = if k == 0 { p(333 + s as u32) } else { p(b + 2 + k as u32) };
                    (ty.round().max(0.0) as u8, p(51 + k as u32 * 8 + s as u32), p(55 + k as u32 * 8 + s as u32), p(b + 5 + k as u32), p(b + k as u32) >= 0.5)
                }),
                sf_par: p(SRC_FILT + s as u32 * 16 + 8) >= 0.5,
                send: p(crate::alchemy_fx::SEND + s as u32).round().clamp(0.0, 8.0) as u8,
                keyscale: p(KEYSCALE + s as u32).round().clamp(0.0, 2.0) as u8,
                wait: p(WAIT + s as u32),
                part: crate::alchemy_partials::PartCfg::read(p, s),
                ana: crate::alchemy_formant::Analyzed::read(p, s),
                route: p(ROUTE_F2 + s as u32),
                samp,
                samp_vol: p(crate::alchemy_zones::SAMP_VOL + s as u32),
                play: {
                    use crate::alchemy_zones as z;
                    let s = s as u32;
                    z::PlayCfg {
                        mode: p(z::LOOP_MODE + s).round().clamp(0.0, 6.0) as u8,
                        reverse: p(z::SAMP_REV + s) >= 0.5,
                        stereo: p(z::STEREO + s) >= 0.5,
                        ls: p(z::LOOP_START + s),
                        le: p(z::LOOP_END + s),
                        position: p(35 + s),
                    }
                },
            };
        }
        morph(&mut sh, p);
        sh.character = d(0);
        sh.m_cut = (p(85) + d(1) * 0.5).clamp(0.0, 1.0);
        sh.m_res = p(86);
        sh.m_drive = (p(87) + pf[5] * 0.6).clamp(0.0, 1.0);
        sh.m_on = p(364) >= 0.5;
        sh.m_type = p(365).round().max(0.0) as u8;
        sh.f2_type = p(368).round().max(0.0) as u8;
        sh.m_fx = p(88);
        sh.f2_fx = p(92);
        sh.m_rack = p(crate::alchemy_fx::SEND + 4).round().clamp(0.0, 4.0) as u8;
        sh.f2_rack = p(crate::alchemy_fx::SEND + 5).round().clamp(0.0, 4.0) as u8;
        sh.f2_on = p(367) >= 0.5;
        sh.f2_cut = p(89);
        sh.f2_res = p(90);
        sh.f2_drive = p(91);
        // Par/Ser: 0 % parallel, 100 % series
        sh.par = p(93);
        sh.env_amt = (pf[2] * 0.8).clamp(-1.0, 1.0);
        sh.amp_env = [
            envt(pf[12], 0.001, 8.0),
            envt(pf[13], 0.02, 12.0),
            pf[14],
            envt(pf[15], 0.01, 10.0),
        ];
        sh.filt_env = [
            p(129).max(0.001),
            p(133) * envt(pf[6], 0.1, 10.0),
            p(135),
            p(137).max(0.01),
        ];
        sh.glide = p(98);
        sh.glide_time = p(VOICE + 1) >= 0.5;
        sh.wide = p(VOICE + 2) >= 0.5;
        sh.tune = p(96) + p(97) / 100.0;
        sh.vol = p(94) / 0.8;
        sh.pan = p(95);
        if let Some(r) = amp_from {
            sh.amp_env = [0.001, 0.001, 1.0, r.max(0.005)];
        }
        sh
    }

    fn update(&mut self) {
        for k in 0..16 {
            self.pf[k] = self.perform(k);
        }
        self.mg.perform = self.pf;
        let params = &self.params;
        let amp = self.amp_from.map(|i| self.mods.ahd[i].r);
        let lfo = (self.sh.lfo1, self.sh.lfo2);
        let ctr = (self.sh.note_index, self.sh.arp_index, self.sh.speed);
        self.sh = Self::build(&|i| params.get(i), &self.pf, &self.defaults, self.rate, amp);
        self.sh.bpm = self.bpm;
        (self.sh.lfo1, self.sh.lfo2) = lfo;
        (self.sh.note_index, self.sh.arp_index, self.sh.speed) = ctr;
        let p = |id: u32| self.params.get(id);
        self.base_cut = self.sh.m_cut;
        self.base_tune = self.sh.tune;
        self.base_sh = self.sh;
        let params = &self.params;
        self.extra.read(&|i| params.get(i));
        self.poly.set_max(p(376).round() as usize);
        self.poly.priority = p(VOICE).round().clamp(0.0, 3.0) as u8;
        self.ch.bend_up = p(391);
        self.ch.bend_down = p(396);
        self.ch.update_bend();
        self.limiter = p(LIMITER) >= 0.5;
    }

    /// Where LFO `i` really is (its phase, 0–1) for the display: the global LFO's phase when
    /// a modulation uses it globally, the newest sounding voice's when it runs per voice, or
    /// None when nothing runs it (the engine only advances routed LFOs).
    pub fn lfo_phase(&self, i: usize) -> Option<f32> {
        let bit = 1u16 << i.min(15);
        if self.used.lfo_g & bit != 0 {
            return Some(self.mg.lfo_ph[i.min(crate::alchemy_mod::N - 1)]);
        }
        if self.used.lfo_v & bit != 0 {
            return self.poly.voices.iter().filter(|v| v.on && !v.killing).min_by(|a, b| a.age.total_cmp(&b.age)).map(|v| v.mv.lfo_ph[i.min(crate::alchemy_mod::N - 1)]);
        }
        None
    }

    /// The voices sounding (not fading out): note, pitch now (semitones) and seconds since
    /// their last trigger.
    pub fn voice_states(&self) -> Vec<(u8, f32, f32)> {
        self.poly.voices.iter().filter(|v| v.on && !v.killing).map(|v| (v.note, v.pitch, v.age)).collect()
    }

    /// MIDI Mono Mode is on and `channel` is a member channel (not the base channel).
    fn mono_member(&self, channel: u8) -> bool {
        match self.p(MONO_MODE).round() as i32 {
            1 => channel != 0,
            2 => channel != 15,
            _ => false,
        }
    }

    /// One note's pitch bend in MIDI Mono Mode: a member channel bends its own voices by Mono
    /// Mode Bend Range; the base channel (or Mono Mode off) is the normal pitch wheel.
    pub fn pitch_bend_ch(&mut self, channel: u8, value: i16) {
        let base = match self.p(MONO_MODE).round() as i32 {
            1 => Some(0),
            2 => Some(15),
            _ => None,
        };
        match base {
            Some(b) if b != channel => {
                let st = value as f32 / 8192.0 * self.p(MONO_BEND);
                for v in self.poly.voices.iter_mut().filter(|v| v.on && v.chan == channel) {
                    v.mpe_bend = st;
                }
            }
            _ => self.pitch_bend(value),
        }
    }

    /// The sample zones (alchemy_zones) for every voice; the zones sounding stop.
    pub fn set_zones(&mut self, doc: Arc<crate::alchemy_zones::ZoneDoc>) {
        for v in &mut self.poly.voices {
            v.zdoc = Some(doc.clone());
            v.zp = Default::default();
        }
        self.preview.clear();
        self.zdoc = Some(doc);
    }

    fn trig_ctx(&self, note: u8, vel: u8) -> crate::alchemy_zones::TrigCtx<'_> {
        let mut pf = [0.0; 8];
        pf.copy_from_slice(&self.pf[..8]);
        crate::alchemy_zones::TrigCtx {
            note,
            vel,
            snap: nearest_snapshot(self.p(17), self.p(18)) as u8 + 1,
            // the Keyswitch knob as the modulation section moves it
            keysw: [0, 1, 2, 3].map(|s| self.mg.ov.apply(crate::alchemy_zones::KEYSW + s, self.p(crate::alchemy_zones::KEYSW + s), 1.0, 10.0)),
            perform: pf,
            pads: [self.pf[8], self.pf[9], self.pf[10], self.pf[11]],
            env: [self.pf[12], self.pf[13], self.pf[14], self.pf[15]],
            cc: &self.mg.cc,
            morph: self.p(MORPH).round() >= 3.0,
        }
    }

    /// The zones the next note on (or note off) plays, for the voices to pick up.
    fn zone_hits(&mut self, note: u8, vel: u8, release: bool) {
        let Some(doc) = self.zdoc.clone() else { return };
        let mut st = std::mem::take(&mut self.zst);
        let mut h = crate::alchemy_zones::Hits::default();
        crate::alchemy_zones::hits(&doc, release, &self.trig_ctx(note, vel), &mut st, &mut h);
        st.serial += 1;
        self.sh.zserial = st.serial;
        self.zst = st;
        if release {
            self.sh.zrel = h;
        } else {
            self.sh.zhits = h;
        }
    }

    /// Group Poly: past a group's limit the oldest of its zones stop.
    fn group_poly(&mut self) {
        let Some(doc) = self.zdoc.clone() else { return };
        for (s, src) in doc.src.iter().enumerate() {
            for (g, gr) in src.groups.iter().enumerate() {
                if gr.poly == 0 {
                    continue;
                }
                let mut all: Vec<(u64, usize, usize)> = Vec::new();
                for (vi, v) in self.poly.voices.iter().enumerate() {
                    if v.on {
                        all.extend(v.group_players(s, g as u8).map(|(k, ser)| (ser, vi, k)));
                    }
                }
                if all.len() > gr.poly as usize {
                    all.sort();
                    let over = all.len() - gr.poly as usize;
                    for &(_, vi, k) in &all[..over] {
                        self.poly.voices[vi].steal(s, k, self.rate);
                    }
                }
            }
        }
    }

    /// A key on the keymap keyboard: the source's zones for the note and velocity, straight to
    /// the outputs (no filters, effects or envelopes).
    pub fn audition_key(&mut self, s: usize, note: u8, vel: u8) {
        let Some(doc) = self.zdoc.clone() else { return };
        let mut st = self.zst.clone();
        let mut h = crate::alchemy_zones::Hits::default();
        crate::alchemy_zones::hits(&doc, false, &self.trig_ctx(note, vel), &mut st, &mut h);
        let play = self.sh.src[s.min(3)].play;
        for &(g, z, gain) in h.of(s.min(3)) {
            if let Some(zn) = doc.src[s].zone(g as usize, z as usize)
                && let Some(a) = zn.audio.as_ref()
            {
                let inc = (lg_dsp::midi_hz(note as f32) / lg_dsp::midi_hz(zn.key as f32) * dsp::semis(zn.coarse + zn.fine / 100.0) * a.rate / self.rate) as f64;
                let p = crate::alchemy_zones::Player::start(zn, &play, g, z, 1.0, 0);
                self.preview.push((s, inc, gain * lg_dsp::db_to_gain(zn.vol_db), true, p));
            }
        }
    }

    /// The zone preview (the > button): the sample at its own pitch with the loop settings, but
    /// without its Tune, Volume and Pan.
    pub fn audition_zone(&mut self, s: usize, g: usize, z: usize) {
        let Some(doc) = self.zdoc.clone() else { return };
        if let Some(zn) = doc.src.get(s).and_then(|x| x.zone(g, z))
            && let Some(a) = zn.audio.as_ref()
        {
            let play = self.sh.src[s].play;
            let p = crate::alchemy_zones::Player::start(zn, &play, g as u8, z as u16, 1.0, 0);
            self.preview.push((s, (a.rate / self.rate) as f64, 1.0, true, p));
        }
    }

    /// Stops auditioning (a quick fade).
    pub fn audition_stop(&mut self) {
        for e in &mut self.preview {
            e.3 = false;
            e.4.fade_step = -1.0 / (0.01 * self.rate);
        }
    }

    /// How many zones of a source are sounding (not fading out).
    pub fn zones_sounding(&self, s: usize) -> usize {
        self.poly.voices.iter().filter(|v| v.on).map(|v| v.zp[s.min(3)].iter().filter(|p| p.on && p.fade_step >= 0.0).count()).sum()
    }

    /// Whether anything is being auditioned.
    pub fn auditioning(&self) -> bool {
        self.preview.iter().any(|e| e.4.on)
    }

    /// The newest zone sounding in a source: (group, zone, position in frames) — the play
    /// position the Sampler element and the waveform show.
    /// The newest sounding voice's play time (seconds) in source `s`'s additive / spectral data:
    /// the Spectral and Additive edit windows' play position line.
    /// The newest sounding voice's granular play position (0–1 of the sample).
    pub fn grain_position(&self, s: usize) -> Option<f32> {
        self.poly.voices.iter().filter(|v| v.on).min_by(|a, b| a.src[s.min(3)].ps.t.total_cmp(&b.src[s.min(3)].ps.t)).map(|v| v.src[s.min(3)].gpos)
    }
    pub fn data_position(&self, s: usize) -> Option<f32> {
        self.poly.voices.iter().filter(|v| v.on && v.src[s.min(3)].at >= 0.0).min_by(|a, b| a.src[s.min(3)].ps.t.total_cmp(&b.src[s.min(3)].ps.t)).map(|v| v.src[s.min(3)].at)
    }
    pub fn zone_position(&self, s: usize) -> Option<(usize, usize, f64)> {
        let mut best: Option<(u64, usize, usize, f64)> = None;
        for v in self.poly.voices.iter().filter(|v| v.on) {
            for p in v.zp[s.min(3)].iter().filter(|p| p.on) {
                if best.is_none_or(|b| p.serial >= b.0) {
                    best = Some((p.serial, p.group as usize, p.zone as usize, p.pos));
                }
            }
        }
        if best.is_none() {
            for e in self.preview.iter().filter(|e| e.0 == s && e.4.on) {
                best = Some((0, e.4.group as usize, e.4.zone as usize, e.4.pos));
            }
        }
        best.map(|b| (b.1, b.2, b.3))
    }

    fn render_preview(&mut self, left: &mut [f32], right: &mut [f32]) {
        let Some(doc) = self.zdoc.clone() else {
            self.preview.clear();
            return;
        };
        for e in &mut self.preview {
            let (s, inc, gain, held) = (e.0, e.1, e.2, e.3);
            let play = self.sh.src[s.min(3)].play;
            let p = &mut e.4;
            let Some(z) = doc.src[s.min(3)].zone(p.group as usize, p.zone as usize) else {
                p.on = false;
                continue;
            };
            for i in 0..left.len().min(right.len()) {
                if !p.on {
                    break;
                }
                let (x, y) = p.next(z, &play, held, inc);
                let f = p.fade;
                p.fade = (p.fade + p.fade_step).clamp(0.0, 1.0);
                if p.fade_step < 0.0 && p.fade <= 0.0 {
                    p.on = false;
                }
                left[i] += x * gain * f * 0.7;
                right[i] += y * gain * f * 0.7;
            }
        }
        self.preview.retain(|e| e.4.on);
    }

    /// The held key Num 1 plays, by Voice Priority (Newest, Oldest, Lowest, Highest).
    fn choose(&self) -> Option<(u8, u8)> {
        let k = &self.keys[..self.nkeys];
        match self.poly.priority {
            1 => k.first().copied(),
            2 => k.iter().min_by_key(|e| e.0).copied(),
            3 => k.iter().max_by_key(|e| e.0).copied(),
            _ => k.last().copied(),
        }
    }

    /// A note starts, by the Trigger Mode (Always, Retrigger, Legato) and Num: with Num 1,
    /// Always triggers once per legato group but glides on every note, Retrigger triggers and
    /// glides on every note, Legato triggers and glides once per legato group; with more voices
    /// every note triggers, Legato gliding only for notes played while others are held.
    fn play_on(&mut self, pitch: u8, vel: u8) {
        let trig = self.p(371).round() as u8;
        let held_before = self.nkeys > 0;
        if let Some(i) = self.keys[..self.nkeys].iter().position(|e| e.0 == pitch) {
            self.keys.copy_within(i + 1..self.nkeys, i);
            self.nkeys -= 1;
        }
        if self.nkeys < self.keys.len() {
            self.keys[self.nkeys] = (pitch, vel);
            self.nkeys += 1;
        }
        let last = self.last;
        if self.poly.max == 1 {
            let (want, wv) = self.choose().unwrap_or((pitch, vel));
            match self.sounding.filter(|_| held_before) {
                Some(cur) => {
                    if want != cur {
                        self.move_mono(cur, want, wv, trig == 1);
                    }
                }
                None => {
                    self.set_from(false, last, false);
                    self.zone_hits(want, wv, false);
                    self.poly.note_on(want, wv, &self.sh, &self.ch.ctl);
                    self.source_poly();
                    self.sounding = Some(want);
                    self.last = want as f32;
                }
            }
        } else {
            self.set_from(held_before, last, false);
            self.zone_hits(pitch, vel, false);
            self.poly.note_on(pitch, vel, &self.sh, &self.ch.ctl);
            self.source_poly();
            self.group_poly();
            self.last = pitch as f32;
        }
        self.sh.from = f32::NAN;
        self.sh.sfrom = [f32::NAN; 4];
        self.sh.retrig = true;
    }

    /// Num 1: the sounding voice moves from `cur` to `want`, gliding (legato, or retriggered).
    fn move_mono(&mut self, cur: u8, want: u8, vel: u8, retrig: bool) {
        self.sh.retrig = retrig;
        let last = self.last;
        self.set_from(true, last, true);
        self.zone_hits(want, vel, false);
        if !self.poly.legato(cur, want, vel, &self.sh, &self.ch.ctl) {
            self.sh.retrig = true;
            self.poly.note_on(want, vel, &self.sh, &self.ch.ctl);
        }
        self.sounding = Some(want);
        self.last = want as f32;
        self.sh.from = f32::NAN;
        self.sh.sfrom = [f32::NAN; 4];
        self.sh.retrig = true;
    }

    fn play_off(&mut self, pitch: u8) {
        let vel = self.keys[..self.nkeys].iter().find(|e| e.0 == pitch).map(|e| e.1).unwrap_or(64);
        self.zone_hits(pitch, vel, true);
        if let Some(i) = self.keys[..self.nkeys].iter().position(|e| e.0 == pitch) {
            self.keys.copy_within(i + 1..self.nkeys, i);
            self.nkeys -= 1;
        }
        if self.poly.max == 1 && self.sounding.is_some() {
            if self.sounding != Some(pitch) {
                return;
            }
            if let Some((want, wv)) = self.choose() {
                // back to a key still held
                let trig = self.p(371).round() as u8;
                return self.move_mono(pitch, want, wv, trig == 1);
            }
            self.sounding = None;
        }
        self.poly.note_off(pitch, &self.sh, &self.ch.ctl);
    }

    /// Reads Logic's plain-text Alchemy preset (the project's AuCU text or an .acp file): the
    /// Perform knob values and the Transform snapshots.
    pub fn load_preset_text(&mut self, text: &str) {
        let mut section = String::new();
        let mut snaps: Vec<[f32; 16]> = Vec::new();
        let mut cur = [0.0f32; 16];
        let mut have = 0u32;
        for line in text.lines() {
            let line = line.trim();
            if line.starts_with('<') && line.ends_with('>') {
                section = line[1..line.len() - 1].to_string();
                continue;
            }
            let Some((k, v)) = line.split_once('=') else {
                continue;
            };
            let (k, v) = (k.trim(), v.trim());
            match section.as_str() {
                "alchemypreset" if k == "Name" => self.name = v.to_string(),
                "perform" => {
                    let Ok(x) = v.parse::<f32>() else { continue };
                    let idx = match k {
                        "_Contrl1" => Some(0),
                        "_Contrl2" => Some(1),
                        "_Contrl3" => Some(2),
                        "_Contrl4" => Some(3),
                        "_Contrl5" => Some(4),
                        "_Contrl6" => Some(5),
                        "_Contrl7" => Some(6),
                        "_Contrl8" => Some(7),
                        "_EnvAtt" => Some(12),
                        "_EnvDec" => Some(13),
                        "_EnvSust" => Some(14),
                        "_EnvRel" => Some(15),
                        "_XyPad1x" => Some(8),
                        "_XyPad1y" => Some(9),
                        "_XyPad2x" => Some(10),
                        "_XyPad2y" => Some(11),
                        "PerVol" => {
                            if have != 0 {
                                snaps.push(cur);
                                have = 0;
                            }
                            None
                        }
                        _ => None,
                    };
                    if let Some(i) = idx {
                        cur[i] = x;
                        have |= 1 << i;
                    }
                }
                _ => {}
            }
        }
        if have != 0 {
            snaps.push(cur);
        }
        if let Some(first) = snaps.first() {
            for (k, &id) in PERFORM_IDS.iter().enumerate() {
                self.params.set(id, first[k]);
            }
            // the eight snapshots (missing ones as snapshot 1)
            for n in 0..8 {
                let src = snaps.get(n).unwrap_or(first);
                for i in 0..16 {
                    self.params.set(snapv(n, i), src[i]);
                }
            }
        }
        self.update();
    }

    /// The modulation section over one block: the instrument-wide modulators move the shared
    /// settings, each voice's own modulators (and every route, through the voice) its own.
    fn run_mods(&mut self, dt: f32) {
        use crate::alchemy_mod as am;
        let b = am::Block { dt, bpm: self.bpm, bend: self.ch.ctl.bend / self.ch.bend_up.max(self.ch.bend_down).max(1.0), wheel: self.ch.ctl.mod_wheel, aftertouch: self.ch.ctl.aftertouch, glide: self.sh.glide };
        self.mg.voices = self.poly.voices.iter().filter(|v| v.on && !v.killing).count();
        self.mg.max_voices = self.poly.max;
        self.mg.step(&self.mods, &b, &self.used);
        let params = &self.params;
        let range = |id: u32| params.def(id).map(|p| (p.min, p.max)).unwrap_or((0.0, 1.0));
        let amp = self.amp_from.map(|i| self.mods.ahd[i].r);
        // instrument-wide
        let mut ov = std::mem::take(&mut self.mg.ov);
        let mut sm = self.mg.smooth;
        am::build_overlay(&self.mods, None, &self.mg, &b, &mut sm, &mut ov, &range);
        self.mg.smooth = sm;
        if ov.n > 0 {
            let keep = (self.sh.lfo1, self.sh.lfo2, self.sh.note_index, self.sh.arp_index, self.sh.speed);
            self.sh = Self::build(&|id| ov.apply(id, params.get(id), range(id).0, range(id).1), &self.pf, &self.defaults, self.rate, amp);
            self.sh.bpm = self.bpm;
            (self.sh.lfo1, self.sh.lfo2, self.sh.note_index, self.sh.arp_index, self.sh.speed) = keep;
        }
        self.racks.modulate(&|id| params.get(id), &ov);
        self.mg.ov = ov;
        // per voice
        let (mods, mg, used, pf, defaults, rate) = (&self.mods, &self.mg, &self.used, &self.pf, &self.defaults, self.rate);
        let base = self.sh;
        for v in self.poly.voices.iter_mut() {
            if !v.on {
                v.own = None;
                continue;
            }
            if v.mv.fresh {
                v.mv.init(mods, mg, v.legato);
            }
            if !used.any_voice {
                v.own = None;
                continue;
            }
            let mut bv = b;
            if v.pat.is_finite() {
                bv.aftertouch = v.pat;
            }
            if v.cc1.is_finite() {
                bv.wheel = v.cc1;
            }
            v.mv.step(mods, &bv, used);
            let mut sm = v.mv.smooth;
            am::build_overlay(mods, Some(&v.mv), mg, &b, &mut sm, &mut v.ov, &range);
            v.mv.smooth = sm;
            if v.ov.n == 0 {
                v.own = None;
                continue;
            }
            let ov = &v.ov;
            let mut o = Self::build(&|id| ov.apply(id, params.get(id), range(id).0, range(id).1), pf, defaults, rate, amp);
            (o.lfo1, o.lfo2, o.note_index, o.arp_index, o.speed) = (base.lfo1, base.lfo2, base.note_index, base.arp_index, base.speed);
            o.bpm = base.bpm;
            v.own = Some(o);
        }
    }

    /// What's in use after the modulation settings changed.
    fn mods_changed(&mut self) {
        use crate::alchemy_mod as am;
        self.used = am::used(&self.mods);
        self.amp_from = self.mods.routes[..self.mods.nroutes].iter().find(|r| r.target == 94 && r.kind == am::K_AHD && self.mods.per_voice(r.kind, r.idx)).map(|r| r.idx.min(am::N - 1));
    }

    /// The parameter's range (for modulation amounts).
    pub fn range(&self, id: u32) -> (f32, f32) {
        self.params.def(id).map(|p| (p.min, p.max)).unwrap_or((0.0, 1.0))
    }

    /// Before a note starts: the counters the Note Property sources read.
    fn count_note(&mut self) {
        let g = &mut self.mg;
        let gap = g.time - g.last_note_t;
        g.last_note_t = g.time;
        self.sh.note_index = g.note_count;
        self.sh.arp_index = g.arp_count;
        self.sh.speed = (gap / 2.0).clamp(0.0, 1.0);
        g.note_count = g.note_count.wrapping_add(1);
        g.arp_count = g.arp_count.wrapping_add(1);
        if self.mg.held == 0 {
            self.mg.first_note(&self.mods);
        }
    }

    /// The user's sample for the granular sources (mono, its root frequency in Hz).
    pub fn set_granular_sample(&mut self, data: Vec<f32>, rate: f32, root_hz: f32) {
        let ratio = self.rate / rate;
        let s = Arc::new((data, root_hz * ratio.recip() * ratio));
        self.sample = Some(s.clone());
        for v in &mut self.poly.voices {
            v.sample = Some(s.clone());
        }
    }
}

impl Plugin for Alchemy {
    fn params(&self) -> &[Param] {
        all_params()
    }
    fn value_text(&self, id: u32, value: f32) -> Option<String> {
        use crate::alchemy_fx as fx;
        if (fx::FXR..fx::FXR + fx::RACKS as u32 * 256).contains(&id) {
            let k = id - fx::FXR;
            let (r, sl, f) = ((k / 256) as usize, ((k % 256) / 24) as usize, (k % 256) % 24);
            let ty = self.params.get(fx::id(r, sl, 0)).round().max(0.0) as usize;
            return fx::knobs(ty).get((f as usize).wrapping_sub(2)).filter(|_| f >= 2).map(|s| fx::text(s, value));
        }
        // Ctrl A–D: the MIDI controller number each one listens to
        if (crate::alchemy_mod::CTRL_CC..crate::alchemy_mod::CTRL_CC + 4).contains(&id) {
            return Some(format!("{}", value.round() as i32));
        }
        // the Transform pad's Rate (0: Off) and Snap Vol
        if id == SNAP_RATE {
            return Some(if value <= 0.0 { "Off".to_string() } else { format!("{:.2} s", value) });
        }
        if (SNAPVOL..SNAPVOL + 8).contains(&id) {
            return Some(format!("{value:.2} dB"));
        }
        // Sample Tempo: Off, or 5–990 BPM
        if (SAMPLE_TEMPO..SAMPLE_TEMPO + 4).contains(&id) {
            return Some(if value < 5.0 { "Off".to_string() } else { format!("{value:.1}") });
        }
        // the sources' Speed: 0–500 % (100 % the original rate)
        if (39..=42).contains(&id) {
            return Some(format!("{:.0} %", value * 500.0));
        }
        // the sources' Vol: a gain shown in dB (−∞ … 0 dB)
        if (19..=22).contains(&id) {
            return Some(if value <= 1e-5 { "-inf dB".to_string() } else { format!("{:.1} dB", 20.0 * value.log10()) });
        }
        crate::alchemy_arp::value_text(id, value)
    }
    fn get(&self, id: u32) -> f32 {
        if (crate::alchemy_extra::FX_PARAM..crate::alchemy_extra::MOD).contains(&id) {
            return self.extra.fx_param(id).unwrap_or(0.0);
        }
        self.params.get(id)
    }
    fn set(&mut self, id: u32, v: f32) {
        if (crate::alchemy_extra::FX_PARAM..crate::alchemy_extra::MOD).contains(&id) {
            self.extra.set_fx_param(id, v);
            return;
        }
        if self.params.set(id, v) {
            if id == 17 || id == 18 {
                self.transform = true;
            } else if let Some(k) = PERFORM_IDS.iter().position(|&x| x == id) {
                self.transform = false;
                // Snapshot Update: a Perform control's change goes to the selected snapshot
                if self.p(SNAP_UPDATE) >= 0.5 {
                    let n = nearest_snapshot(self.p(17), self.p(18));
                    self.params.set(snapv(n, k), v);
                }
            } else if (SNAPV..SNAPV + 128).contains(&id) {
                self.transform = true;
            }
            self.latch_turns_on(id, v);
            self.link_env(id, v);
            let sar = self.sarp_changed(id);
            let params = &self.params;
            if sar && aa_is_sarp(id) {
                return;
            }
            if self.arp_cfg.read_changed(id, &|i| params.get(i)) || self.racks.read_changed(id, &|i| params.get(i)) {
                return;
            }
            if self.mods.read_changed(id, &|i| params.get(i)) {
                self.mods_changed();
                // the knobs that are both a modulator's and the voices' (LFO 1–2, AHDSR 1–2)
                if !(100..=137).contains(&id) && !(crate::alchemy_mod::ROUTE..=crate::alchemy_mod::CTRL_CC + 4).contains(&id) && !(crate::alchemy_mod::AHD..crate::alchemy_mod::MSEG).contains(&id) {
                    return;
                }
            }
            self.update();
        }
    }
    fn reset(&mut self) {
        for v in &mut self.poly.voices {
            v.on = false;
        }
        for d in &mut self.delay {
            d.clear();
        }
        self.room.reset();
        self.ch.reset();
        self.extra.reset();
        self.racks.reset();
        self.nkeys = 0;
        self.sounding = None;
        self.last = f32::NAN;
        let mut ev = [crate::alchemy_arp::ArpEv::Off(0); 32];
        self.arp.clear(&mut ev);
        for a in self.sarps.iter_mut() {
            a.arp.clear(&mut ev);
        }
        self.update();
    }
    fn tail(&self) -> f32 {
        self.sh.amp_env[3] + 2.0 + if self.extra.fx.iter().any(|f| f.is_some()) || self.racks.tail() { 6.0 } else { 0.0 }
    }
}

impl Instrument for Alchemy {
    // (lift: release velocity shortens the release)
    crate::lift_methods!(poly);
    fn pitch_bend_ch(&mut self, channel: u8, value: i16) {
        Alchemy::pitch_bend_ch(self, channel, value)
    }
    /// Polyphonic aftertouch: that key's voices modulate by their own pressure.
    fn poly_pressure(&mut self, _channel: u8, note: u8, value: u8) {
        for v in self.poly.voices.iter_mut().filter(|v| v.on && v.note == note) {
            v.pat = value as f32 / 127.0;
        }
    }
    /// MIDI Mono Mode: a member channel's pressure and mod wheel go to its own voice; the base
    /// channel's (or Mono Mode off) are the normal ones.
    fn pressure_ch(&mut self, channel: u8, value: u8) {
        match self.mono_member(channel) {
            true => {
                for v in self.poly.voices.iter_mut().filter(|v| v.on && v.chan == channel) {
                    v.pat = value as f32 / 127.0;
                }
            }
            false => self.pressure(value),
        }
    }
    fn controller_ch(&mut self, channel: u8, cc: u8, value: u8) {
        if cc == 1 && self.mono_member(channel) {
            for v in self.poly.voices.iter_mut().filter(|v| v.on && v.chan == channel) {
                v.cc1 = value as f32 / 127.0;
            }
        } else if cc == 74 && self.mono_member(channel) {
            // (MPE slide: that channel's voices' brightness)
            self.poly.mpe.controller(channel, cc, value);
        } else {
            self.controller(cc, value)
        }
    }
    fn note_on(&mut self, pitch: u8, velocity: u8) {
        if velocity == 0 {
            return self.note_off(pitch);
        }
        // a note keyswitch (a group's Keyswitch rule with a note range) switches, not plays
        if let Some(doc) = self.zdoc.clone()
            && crate::alchemy_zones::keyswitch_note(&doc, &mut self.zst, pitch)
        {
            self.switch_keys |= 1u128 << pitch;
            return;
        }
        // the Transform pad's Octave: its first eight notes switch snapshots 1–8 (not played)
        let oct = self.p(SNAP_OCTAVE).round() as i32;
        if oct > 0 {
            let base = (oct - 1) * 12;
            let k = pitch as i32 - base;
            if (0..8).contains(&k) {
                let (x, y) = snapshot_centre(k as usize);
                let rate = self.p(SNAP_RATE);
                if rate <= 0.0 {
                    self.params.set(17, x);
                    self.params.set(18, y);
                    self.transform = true;
                    self.update();
                } else {
                    self.pad_to = Some((x, y, rate));
                }
                self.switch_keys |= 1u128 << pitch;
                return;
            }
        }
        if self.extra.held == 0 {
            self.extra.mseg_t = 0.0;
        }
        if self.per_source() {
            return self.sarp_note_on(pitch, velocity);
        }
        if self.arp_sel == 0 && self.arp_cfg.mode != 0 {
            if self.arp.held() == 0 {
                self.mg.arp_count = 0;
            }
            if self.arp.note_on(&self.arp_cfg, pitch, velocity, self.mg.beats, self.bpm, self.playing) {
                self.extra.held += 1;
                return;
            }
        }
        self.sh.note_pan = 0.0;
        self.sh.arp_mod = [0.0; 2];
        self.count_note();
        self.extra.held += 1;
        self.mg.held = self.extra.held;
        self.play_on(pitch, velocity);
    }
    fn note_off(&mut self, pitch: u8) {
        if self.switch_keys & (1u128 << pitch) != 0 {
            self.switch_keys &= !(1u128 << pitch);
            return;
        }
        self.extra.held = self.extra.held.saturating_sub(1);
        if self.extra.held == 0 && self.mg.held > 0 {
            self.mg.held = 0;
            self.mg.all_released();
        }
        if self.per_source() {
            return self.sarp_note_off(pitch);
        }
        if self.arp_sel == 0 && self.arp_cfg.mode != 0 && self.arp.note_off(&self.arp_cfg, pitch) {
            return;
        }
        self.play_off(pitch);
    }
    fn set_tempo(&mut self, bpm: f64) {
        self.extra.set_tempo(bpm);
        self.bpm = bpm as f32;
    }
    fn set_transport(&mut self, t: lg_dsp::Transport) {
        if t.playing {
            self.mg.beats = t.beats;
        } else if self.playing {
            // stopping the transport stops the arpeggiator
            self.stop_arps();
            self.extra.held = 0;
        }
        self.playing = t.playing;
        self.bpm = t.bpm as f32;
    }
    fn side_chain(&mut self, left: &[f32], right: &[f32]) {
        self.side = left.iter().chain(right).fold(0.0f32, |a, &b| a.max(b.abs()));
    }
    fn pressure(&mut self, value: u8) {
        self.ch.ctl.aftertouch = value as f32 / 127.0;
    }
    fn as_any_mut(&mut self) -> Option<&mut dyn std::any::Any> {
        Some(self)
    }
    fn as_any(&self) -> Option<&dyn std::any::Any> {
        Some(self)
    }
    fn controller(&mut self, cc: u8, value: u8) {
        if cc == 123 || cc == 120 {
            self.nkeys = 0;
            self.sounding = None;
            return self.poly.all_notes_off(&self.sh, &self.ch.ctl);
        }
        self.mg.cc[(cc as usize).min(127)] = value as f32 / 127.0;
        // the ModWheel pop-up: the wheel moves a Perform control (or the inverse)
        let wt = self.p(SNAP_WHEEL).round() as usize;
        if cc == 1 && wt > 0 {
            let (k, inv) = ((wt - 1) % 16, wt > 16);
            let x = value as f32 / 127.0;
            if self.params.set(PERFORM_IDS[k], if inv { 1.0 - x } else { x }) {
                self.transform = false;
                self.update();
            }
        }
        if let Some(d) = self.ch.cc(cc, value) {
            self.poly.sustain(d, &self.sh, &self.ch.ctl);
        }
    }
    fn note_on_ch(&mut self, channel: u8, pitch: u8, velocity: u8) {
        // (MIDI Mono Mode as an MPE zone: member channels' CC 74 per voice)
        let base = match self.p(MONO_MODE).round() as i32 {
            1 => Some(0),
            2 => Some(15),
            _ => None,
        };
        self.poly.mpe.follow_mono(base, self.p(MONO_BEND));
        self.poly.mpe.cur = channel;
        self.sh.chan = channel;
        self.note_on(pitch, velocity);
        self.sh.chan = 0;
        self.poly.mpe.cur = crate::poly::NO_CH;
    }
    fn pitch_bend(&mut self, value: i16) {
        self.ch.set_bend(value);
    }
    fn render(&mut self, left: &mut [f32], right: &mut [f32]) {
        let n = left.len().min(right.len());
        let mut sl = [0.0f32; CHUNK];
        let mut sr = [0.0f32; CHUNK];
        let (gl, gr) = self.ch.out_gains();
        // the pad gliding to a keyswitched snapshot at the Rate
        if let Some((tx, ty, left)) = self.pad_to {
            let dt = n as f32 / self.rate;
            let k = (dt / left.max(1e-4)).min(1.0);
            let (x, y) = (self.p(17), self.p(18));
            self.params.set(17, x + (tx - x) * k);
            self.params.set(18, y + (ty - y) * k);
            self.transform = true;
            self.pad_to = if k >= 1.0 { None } else { Some((tx, ty, left - dt)) };
            self.update();
        }
        let vol = lg_dsp::db_to_gain(self.p(99) + self.snap_vol());
        let fx = self.perform(4);
        let (dl, dr) = (0.375 * self.rate, 0.25 * self.rate);
        let mut pos = 0;
        while pos < n {
            let m = (n - pos).min(CHUNK);
            let dt = m as f32 / self.rate;
            self.sh.lfo1 = self
                .lfo1
                .step(0, self.p(100).max(0.05) * 1.3 * dt, &mut self.rng);
            self.sh.lfo2 = self
                .lfo2
                .step(1, self.p(101).max(0.05) * 0.1 * dt, &mut self.rng);
            // the Arpeggiator plays the held keys (its knobs as the modulation section moves them)
            if self.arp_sel != 0 {
                self.sarp_advance(dt);
            } else if self.arp_cfg.mode != 0 || self.arp.running {
                use crate::alchemy_arp as aa;
                let keep = (self.arp_cfg.mode, self.arp_cfg.pattern, self.arp_cfg.rate, self.arp_cfg.length, self.arp_cfg.swing, self.arp_cfg.octaves, self.arp_cfg.note_vel);
                let ov = &self.mg.ov;
                if ov.n > 0 {
                    let pr = &self.params;
                    let m = |id: u32| {
                        let (lo, hi) = pr.def(id).map(|d| (d.min, d.max)).unwrap_or((0.0, 1.0));
                        ov.apply(id, pr.get(id), lo, hi)
                    };
                    let c = &mut self.arp_cfg;
                    c.mode = m(aa::MODE).round() as u8;
                    c.pattern = (m(aa::PATTERN).round().clamp(1.0, 16.0) as usize) - 1;
                    c.rate = (m(aa::RATE).round().max(0.0) as usize).min(aa::RATES.len() - 1);
                    c.length = m(aa::LENGTH);
                    c.swing = m(aa::SWING);
                    c.octaves = m(aa::OCTAVE).round().clamp(1.0, 4.0) as u8;
                    c.note_vel = m(aa::NOTE_VEL);
                }
                let mut ev = [aa::ArpEv::Off(0); 32];
                let k = if self.arp_cfg.mode == 0 { self.arp.clear(&mut ev) } else { self.arp.advance(&self.arp_cfg, dt, self.bpm, &mut ev) };
                (self.arp_cfg.mode, self.arp_cfg.pattern, self.arp_cfg.rate, self.arp_cfg.length, self.arp_cfg.swing, self.arp_cfg.octaves, self.arp_cfg.note_vel) = keep;
                for e in &ev[..k] {
                    match *e {
                        aa::ArpEv::On(nt) => {
                            if nt.step == 0 {
                                self.mg.arp_count = 0;
                            }
                            let held = self.mg.held;
                            self.count_note();
                            self.mg.held = held.max(1);
                            self.sh.note_pan = nt.pan;
                            self.sh.arp_mod = [nt.m1, nt.m2];
                            self.sh.playhead = nt.step as f32 / nt.steps.max(1) as f32;
                            self.play_on(nt.pitch, nt.vel)
                        }
                        aa::ArpEv::Off(p) => self.play_off(p),
                    }
                }
            }
            // the MSEG and the modulation rack move the settings from where the knobs put them
            let mseg = self.extra.mseg_level();
            if self.extra.mseg_on || self.extra.nmods > 0 || self.used.any {
                let (l1, l2) = (self.sh.lfo1, self.sh.lfo2);
                let ctr = (self.sh.note_index, self.sh.arp_index, self.sh.speed);
                self.sh = self.base_sh;
                self.sh.lfo1 = l1;
                self.sh.lfo2 = l2;
                (self.sh.note_index, self.sh.arp_index, self.sh.speed) = ctr;
            }
            if self.used.any {
                self.run_mods(dt);
            } else {
                self.racks.modulate(&|id| self.params.get(id), &crate::alchemy_mod::Overlay::default());
            }
            if self.extra.mseg_on {
                self.extra.mseg_t += dt;
                self.sh.m_cut = (self.base_cut + self.extra.mseg_amt[0] * mseg * 0.5).clamp(0.0, 1.0);
                self.sh.tune = self.base_tune + self.extra.mseg_amt[2] * mseg;
            }
            let mut mvol = if self.extra.mseg_on { (1.0 + self.extra.mseg_amt[1] * mseg).max(0.0) } else { 1.0 };
            for k in 0..self.extra.nmods {
                let (src, tg, depth) = self.extra.mods[k];
                let ctl = self.ch.ctl;
                let x = match src {
                    1 => self.sh.lfo1,
                    2 => self.sh.lfo2,
                    3 => mseg,
                    4 => ctl.mod_wheel,
                    5 => ctl.aftertouch,
                    6 => ctl.bend / 12.0,
                    _ => self.extra.arp_set.step_vel[self.extra.arp.current_step() % crate::arp::STEPS],
                } * depth;
                let sh = &mut self.sh;
                match tg {
                    1 => sh.m_cut = (sh.m_cut + x * 0.5).clamp(0.0, 1.0),
                    2 => sh.m_res = (sh.m_res + x * 0.5).clamp(0.0, 1.0),
                    3 => sh.m_drive = (sh.m_drive + x * 0.5).clamp(0.0, 1.0),
                    4 => sh.f2_cut = (sh.f2_cut + x * 0.5).clamp(0.0, 1.0),
                    5 => sh.tune += x * 12.0,
                    6 => mvol *= (1.0 + x).max(0.0),
                    7..=10 => sh.src[(tg - 7) as usize].vol = (sh.src[(tg - 7) as usize].vol * (1.0 + x)).max(0.0),
                    11..=14 => sh.src[(tg - 11) as usize].pan = (sh.src[(tg - 11) as usize].pan + x).clamp(-1.0, 1.0),
                    15..=18 => sh.src[(tg - 15) as usize].semis += x * 12.0,
                    19..=22 => sh.src[(tg - 19) as usize].position = (sh.src[(tg - 19) as usize].position + x * 0.5).clamp(0.0, 1.0),
                    _ => {}
                }
            }
            sl[..m].fill(0.0);
            sr[..m].fill(0.0);
            self.poly
                .render(&mut sl[..m], &mut sr[..m], &self.sh, &self.ch.ctl);
            // what the main filters send past the effects
            let mut drl = [0.0f32; CHUNK];
            let mut drr = [0.0f32; CHUNK];
            let mut any_dry = false;
            let mut rkl = [[0.0f32; CHUNK]; 4];
            let mut rkr = [[0.0f32; CHUNK]; 4];
            let mut rk_any = [false; 4];
            for v in self.poly.voices.iter_mut() {
                if v.dry_n == m {
                    for i in 0..m {
                        drl[i] += v.dry[i].0;
                        drr[i] += v.dry[i].1;
                    }
                    any_dry = true;
                    for k in 0..4 {
                        if v.rk_used[k] {
                            for i in 0..m {
                                rkl[k][i] += v.rk[k][i].0;
                                rkr[k][i] += v.rk[k][i].1;
                            }
                            rk_any[k] = true;
                        }
                    }
                }
                v.dry_n = 0;
                v.rk_used = [false; 4];
            }
            // racks A–D: their effects, then mixed in with the dry part
            for k in 0..4 {
                if rk_any[k] || self.racks.used[k + 1] {
                    self.racks.process(k + 1, self.bpm, &mut rkl[k][..m], &mut rkr[k][..m]);
                    for i in 0..m {
                        drl[i] += rkl[k][i];
                        drr[i] += rkr[k][i];
                    }
                    any_dry = true;
                }
            }
            // the levels (envelope followers, and the window's source / filter meters)
            {
                let mut lv = [0.0f32; 6];
                for v in self.poly.voices.iter().filter(|v| v.on) {
                    for k in 0..6 {
                        lv[k] += v.lv[k];
                    }
                }
                self.mg.levels[..6].copy_from_slice(&lv);
                self.mg.levels[6] = sl[..m].iter().chain(&sr[..m]).fold(0.0f32, |a, &b| a.max(b.abs()));
                self.mg.levels[8] = self.side;
            }
            if mvol != 1.0 {
                for i in 0..m {
                    sl[i] *= mvol;
                    sr[i] *= mvol;
                }
            }
            if self.racks.used[0] {
                self.racks.process(0, self.bpm, &mut sl[..m], &mut sr[..m]);
            }
            self.extra.process_fx(&mut sl[..m], &mut sr[..m]);
            if fx > 0.0 {
                for i in 0..m {
                    let wl = self.delay[0].tap(dl as usize);
                    let wr = self.delay[1].tap(dr as usize);
                    self.delay[0].push(sl[i] + wr * 0.35);
                    self.delay[1].push(sr[i] + wl * 0.35);
                    sl[i] += wl * fx * 0.5;
                    sr[i] += wr * fx * 0.5;
                }
                self.room.process(&mut sl[..m], &mut sr[..m], fx * 1.2);
            }
            if self.used.envf != 0 {
                self.mg.levels[7] = sl[..m].iter().chain(&sr[..m]).fold(0.0f32, |a, &b| a.max(b.abs()));
            }
            if any_dry {
                for i in 0..m {
                    sl[i] += drl[i];
                    sr[i] += drr[i];
                }
            }
            if self.limiter {
                for i in 0..m {
                    sl[i] = dsp::soft_clip(sl[i] * vol) / vol.max(1e-6);
                    sr[i] = dsp::soft_clip(sr[i] * vol) / vol.max(1e-6);
                }
            }
            for i in 0..m {
                left[pos + i] += sl[i] * gl * vol;
                right[pos + i] += sr[i] * gr * vol;
            }
            pos += m;
        }
        if !self.preview.is_empty() {
            self.render_preview(&mut left[..n], &mut right[..n]);
        }
    }
}
