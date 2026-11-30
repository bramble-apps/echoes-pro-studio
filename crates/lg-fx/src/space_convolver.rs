//! Space Convolver (working name): the stand-in for Logic's Space Designer, a convolution
//! reverb whose impulse responses we synthesise ourselves (Logic's sampled IRs are Apple's
//! recordings and aren't used).
//!
//! The response is built the way Space Designer's "Synthesized IR" mode describes a space:
//! - Length and Size set its duration; Init / End Density set how sparse the first
//!   reflections are and how quickly they thicken into a smooth tail.
//! - The volume envelope (initial level, attack time, decay time, end level) shapes it; the
//!   filter envelope sweeps a low-pass over it (initial, maximum and end cutoff), giving the
//!   natural darkening of a real tail; Filter Mode and Resonance as Logic's.
//! - Stereo Spread decorrelates left and right (separately below and above ~300 Hz).
//! - Reverse plays it backwards; Predelay delays it.
//! - Output Dry / Wet in dB.
//! The responses are normalised to a fixed energy so Wet behaves alike for every length.
//! The convolution itself is zero-latency (see convolve.rs).
//!
//! Beyond the decoded block (our ids from 3000: Logic's block has 2590 floats, so ours sit past
//! it; Latency Compensation is Logic's float 23, R9 map): Synthesized IR / Sampled IR mode, the sampled
//! impulse response (a WAV the user loads: kept in ~/.config/bramble-studio/impulse-responses,
//! also read from ~/Music/Impulse Responses; Apple's IRs are never shipped), IR Offset, Quality
//! (Lo-Fi / Low / Medium / High), the volume envelope's LIN / EXP decay, Density Ramp Time and
//! Reflection Shape, the six-band Output EQ (high-pass, low shelf, two peaks, high shelf,
//! low-pass), Volume Compensation, the Input mode (Stereo / Mono), Predelay Sync and X-Over.
//! Sampled IRs are shaped by the same envelopes, filter, length and size (size resamples them),
//! up to six seconds.
//!
//! Parameter positions follow the research map where it anchors them (Predelay, Reverse, the
//! envelopes, filter, densities, spreads, Size); Output Dry / Wet and Length are placed at the
//! unlabelled floats next to Predelay and are unconfirmed. Responses are regenerated when a
//! setting changes (in `set`, not in `process`).

use crate::convolve::Convolver;
use crate::util::{Biquad, Coefs, Delay, Noise, Values, db, plugin_impl};
use lg_dsp::{Param, Unit};

const DRY: u32 = 19;
const WET: u32 = 20;
const PREDELAY: u32 = 21;
const LENGTH: u32 = 22;
const REVERSE: u32 = 27;
const V_INIT: u32 = 28;
const V_ATTACK: u32 = 29;
const V_DECAY: u32 = 34;
const V_END: u32 = 39;
const F_INIT: u32 = 40;
const F_ATTACK: u32 = 41;
const F_MAX: u32 = 46;
const F_DECAY: u32 = 47;
const F_END: u32 = 52;
pub const FILTER: u32 = 54;
pub const F_MODE: u32 = 55;
pub const F_RES: u32 = 57;
const SPREAD_LO: u32 = 60;
const INIT_DENS: u32 = 63;
const END_DENS: u32 = 66;
const SIZE: u32 = 104;
const SPREAD_HI: u32 = 110;

const MODES: &[&str] = &["HP 12dB", "BP 6dB", "LP 6dB", "LP 12dB", "LP 24dB"];

pub const IR_MODE: u32 = 3000;
pub const SAMPLED_IR: u32 = 3001;
pub const QUALITY: u32 = 3002;
pub const IR_OFFSET: u32 = 3003;
pub const DECAY_EXP: u32 = 3004;
pub const RAMP_TIME: u32 = 3005;
pub const REFL_SHAPE: u32 = 3006;
pub const EQ_ON: u32 = 3010;
/// Output EQ bands 1..6 at 3011 + 3 (band − 1): frequency, gain (or order for 1 and 6), Q.
pub const EQ_BASE: u32 = 3011;
pub const VOL_COMP: u32 = 3031;
pub const INPUT_MODE: u32 = 3032;
pub const PREDELAY_SYNC: u32 = 3033;
pub const XOVER: u32 = 3034;
pub const LATENCY_COMP: u32 = 23;
/// The display mode bar's Volume Env and Density Env On/Off (Filter Env On/Off is `FILTER`:
/// it switches the filter and its envelope together, as Logic's does).
pub const VOL_ENV_ON: u32 = 3036;
pub const DENS_ENV_ON: u32 = 3037;
pub const FILTER_ENV_ON: u32 = FILTER;
/// The curve shape of the volume attack and the filter attack / decay phases (the volume decay's
/// is `DECAY_EXP`): 0 linear, 1 exponential, 2 logarithmic, 3 S curve (the Bezier handles).
pub const SHAPE_VA: u32 = 3040;
pub const SHAPE_FA: u32 = 3041;
pub const SHAPE_FD: u32 = 3042;
/// The random seed of the synthesized IR: each click of Synthesized IR picks a new one.
pub const SEED: u32 = 3043;
/// Surround output: how much of the source LFE feeds the reverb input (dB, off at the bottom),
/// the centre channel's reverb level (dB), and the front / rear balance (0 rear .. 1 front); with
/// height channels the balance is split into Bottom / Top (0 ear level .. 1 height) and
/// Front / Rear.
pub const LFE_REV: u32 = 3044;
pub const C_LEVEL: u32 = 3045;
pub const BAL: u32 = 3046;
pub const BAL_BT: u32 = 3047;
pub const BAL_FR: u32 = 3048;

pub const SHAPES: &[&str] = &["LIN", "EXP", "LOG", "S"];

/// A phase's progress `k` (0..1) bent by curve shape `kind` (0 linear, 1 exponential: slow start,
/// 2 logarithmic: fast start, 3 S curve).
pub fn phase_shape(kind: usize, k: f32) -> f32 {
    let k = k.clamp(0.0, 1.0);
    match kind {
        1 => ((3.0 * k).exp() - 1.0) / (3.0f32.exp() - 1.0),
        2 => 1.0 - ((3.0 * (1.0 - k)).exp() - 1.0) / (3.0f32.exp() - 1.0),
        3 => k * k * (3.0 - 2.0 * k),
        _ => k,
    }
}

/// The filter envelope's level (0..1) at time `t` (0..1 of the IR): the attack to the maximum
/// over `fa_n` (the attack's share of the IR), then the decay to the end level over `fd`.
pub fn filter_level(fi: f32, fa_n: f32, fm: f32, fd: f32, fe: f32, t: f32, sa: usize, sd: usize) -> f32 {
    if t < fa_n {
        fi + (fm - fi) * phase_shape(sa, t / fa_n.max(1e-4))
    } else {
        fm + (fe - fm) * phase_shape(sd, ((t - fa_n) / (fd.max(0.02) * (1.0 - fa_n)).max(1e-4)).min(1.0))
    }
}

/// How much the surround reverb output of `ch` is scaled by the balance sliders (`bal`: Bal when
/// the format has no height channels, else `bt` Bottom/Top and `fr` Front/Rear; each 0..1, 0.5
/// neutral). The centre is untouched here (its own C level); Lm / Rm are the pivot of the 7.1
/// balance, and Lc / Rc count as front.
pub fn balance_gain(ch: lg_dsp::surround::Ch, height_fmt: bool, bal: f32, bt: f32, fr: f32) -> f32 {
    use lg_dsp::surround::Ch;
    let up = |x: f32| (x * 2.0).min(1.0);
    let rear = matches!(ch, Ch::Ls | Ch::Rs | Ch::S | Ch::Lts | Ch::Rts);
    let pivot = matches!(ch, Ch::C | Ch::Lm | Ch::Rm | Ch::Lfe);
    if pivot {
        return 1.0;
    }
    let front_g = if rear { up(1.0 - if height_fmt { fr } else { bal }) } else { up(if height_fmt { fr } else { bal }) };
    if !height_fmt {
        return front_g;
    }
    let top_g = if ch.height() { up(bt) } else { up(1.0 - bt) };
    front_g * top_g
}

/// Processing divider of a Quality setting: Lo-Fi works at a quarter of the sample rate, Low at
/// half, Medium / High at the full rate. Lower rates cost far less and fit an IR 4x / 2x as long.
pub fn quality_div(q: usize) -> usize {
    [4, 2, 1, 1][q.min(3)]
}

/// The Input slider's crossfeed `c` (0 Stereo, 0.5 Mono, 1 XStereo): each side gets
/// `1 - c` of itself and `c` of the other.
pub fn input_mix(l: f32, r: f32, c: f32) -> (f32, f32) {
    (l * (1.0 - c) + r * c, r * (1.0 - c) + l * c)
}

/// The parameters an envelope view resets (Action > Reset Selected Envelope): 0 volume,
/// 1 filter, 2 density, 3 the Output EQ (Reset EQ).
pub fn view_params(view: usize) -> Vec<u32> {
    match view {
        0 => vec![V_INIT, V_ATTACK, V_DECAY, V_END, DECAY_EXP, SHAPE_VA],
        1 => vec![F_INIT, F_ATTACK, F_MAX, F_DECAY, F_END, F_MODE, F_RES, SHAPE_FA, SHAPE_FD],
        2 => vec![INIT_DENS, END_DENS, RAMP_TIME, REFL_SHAPE],
        _ => (EQ_BASE..EQ_BASE + 18).collect(),
    }
}

/// Default values of `ids` (for the Action menu's resets and Load IR & Init).
pub fn defaults_of(ids: &[u32]) -> Vec<(u32, f32)> {
    ids.iter().filter_map(|id| PARAMS.iter().find(|p| p.id == *id).map(|p| (*id, p.default))).collect()
}

/// Load IR & Init: every envelope back to its defaults.
pub fn init_envelopes() -> Vec<(u32, f32)> {
    defaults_of(&(0..3).flat_map(view_params).collect::<Vec<_>>())
}

/// Envelope node handles for the main display: (time 0..1, level 0..1, the parameter the
/// node sets horizontally, its time mapping, the parameter it sets vertically and its range).
/// Each node can set two fields at once (e.g. Decay / End Level).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Node {
    pub t: f32,
    pub level: f32,
    /// (param, value at t = 0, value at t = 1): time = linear between them from `t0..t1`.
    pub h: Option<(u32, f32, f32)>,
    /// (param, value at level 0, value at level 1).
    pub v: Option<(u32, f32, f32)>,
}

pub fn nodes(g: &dyn Fn(u32) -> f32, view: usize) -> Vec<Node> {
    match view {
        0 => {
            let (vi, va, vd, ve) = (g(V_INIT) / 100.0, g(V_ATTACK) * 0.5, g(V_DECAY).max(0.02), g(V_END) / 100.0);
            let kv = 1.0 / (1.0 - va).max(1e-3);
            vec![
                Node { t: 0.0, level: vi, h: None, v: Some((V_INIT, 0.0, 100.0)) },
                Node { t: va, level: 1.0, h: Some((V_ATTACK, 0.0, 2.0)), v: None },
                Node { t: va + vd * (1.0 - va), level: ve, h: Some((V_DECAY, -va * kv, (1.0 - va) * kv)), v: Some((V_END, 0.0, 100.0)) },
            ]
        }
        1 => {
            let (fi, fa, fm, fd, fe) = (g(F_INIT) / 100.0, g(F_ATTACK) * 0.5, g(F_MAX) / 100.0, g(F_DECAY).max(0.02), g(F_END) / 100.0);
            let k = 1.0 / (1.0 - fa).max(1e-3);
            vec![
                Node { t: 0.0, level: fi, h: None, v: Some((F_INIT, 0.0, 100.0)) },
                Node { t: fa, level: fm, h: Some((F_ATTACK, 0.0, 2.0)), v: Some((F_MAX, 0.0, 100.0)) },
                Node { t: fa + fd * (1.0 - fa), level: fe, h: Some((F_DECAY, -fa * k, (1.0 - fa) * k)), v: Some((F_END, 0.0, 100.0)) },
            ]
        }
        _ => {
            let (d0, d1, ramp) = (g(INIT_DENS) / 100.0, g(END_DENS).clamp(0.0, 1.0), g(RAMP_TIME).clamp(0.01, 1.0));
            vec![Node { t: 0.0, level: d0, h: None, v: Some((INIT_DENS, 0.0, 100.0)) }, Node { t: ramp, level: d1, h: Some((RAMP_TIME, 0.0, 1.0)), v: Some((END_DENS, 0.0, 1.0)) }]
        }
    }
}

/// A node dragged to (`t`, `level`) in display units: the parameter values it sets
/// (`axis`: 0 both, 1 horizontal only, 2 vertical only).
pub fn drag_node(n: &Node, t: f32, level: f32, axis: u8) -> Vec<(u32, f32)> {
    let mut out = Vec::new();
    if axis != 2 {
        if let Some((id, a, b)) = n.h {
            out.push((id, (a + (b - a) * t.clamp(0.0, 1.0)).clamp(0.0, 1.0)));
        }
    }
    if axis != 1 {
        if let Some((id, a, b)) = n.v {
            out.push((id, a + (b - a) * level.clamp(0.0, 1.0)));
        }
    }
    out
}

/// The Output EQ's response in dB at `freqs` (for the main display), and each band's own
/// response (`band`: Some(0..6)).
pub fn eq_response_db(g: &dyn Fn(u32) -> f32, rate: f32, freqs: &[f32], band: Option<usize>) -> Vec<f32> {
    let c = eq_coefs(g, rate);
    let pick: &[usize] = match band {
        Some(0) => &[0, 6],
        Some(5) => &[5, 7],
        Some(b) => &[[0, 1, 2, 3, 4, 5][b.min(5)]],
        None => &[0, 1, 2, 3, 4, 5, 6, 7],
    };
    freqs.iter().map(|f| pick.iter().map(|k| lg_dsp::gain_to_db(c[*k].magnitude(rate, *f).max(1e-6))).sum()).collect()
}

/// The Output EQ's sections (on or off aside): high-pass (with a second section for 18 and
/// 24 dB/Oct), low shelf, two peaks, high shelf, low-pass. Q acts on bands 1 and 6 only at
/// 12 dB/Oct, as Logic's.
fn eq_coefs(p: &dyn Fn(u32) -> f32, r: f32) -> [Coefs; 8] {
    let mut c = [Coefs::THRU; 8];
    let f = |b: u32| p(EQ_BASE + 3 * b).min(r * 0.45);
    let g = |b: u32| p(EQ_BASE + 3 * b + 1);
    let q = |b: u32| p(EQ_BASE + 3 * b + 2);
    let hp_order = p(EQ_BASE + 1).round() as usize;
    let lp_order = p(EQ_BASE + 16).round() as usize;
    if f(0) > 20.5 {
        c[0] = match hp_order {
            0 => Coefs::hp1(r, f(0)),
            1 => Coefs::highpass(r, f(0), q(0)),
            _ => Coefs::highpass(r, f(0), 0.707),
        };
        if hp_order >= 2 {
            c[6] = if hp_order == 2 { Coefs::hp1(r, f(0)) } else { Coefs::highpass(r, f(0), 0.707) };
        }
    }
    c[1] = if g(1).abs() > 0.01 { Coefs::low_shelf(r, f(1), q(1), g(1)) } else { Coefs::THRU };
    c[2] = if g(2).abs() > 0.01 { Coefs::peak(r, f(2), q(2), g(2)) } else { Coefs::THRU };
    c[3] = if g(3).abs() > 0.01 { Coefs::peak(r, f(3), q(3), g(3)) } else { Coefs::THRU };
    c[4] = if g(4).abs() > 0.01 { Coefs::high_shelf(r, f(4), q(4), g(4)) } else { Coefs::THRU };
    if f(5) < 19999.0 {
        c[5] = match lp_order {
            0 => Coefs::lp1(r, f(5)),
            1 => Coefs::lowpass(r, f(5), q(5)),
            _ => Coefs::lowpass(r, f(5), 0.707),
        };
        if lp_order >= 2 {
            c[7] = if lp_order == 2 { Coefs::lp1(r, f(5)) } else { Coefs::lowpass(r, f(5), 0.707) };
        }
    }
    c
}

/// The IR Format display: the channel format of a sampled IR file.
pub fn ir_format(path: &std::path::Path) -> &'static str {
    crate::ir_files::format_name(path)
}

/// The display mode bar's views: Volume Env, Filter Env, Density Env, Output EQ.
pub const VIEWS: [&str; 4] = ["Volume Env", "Filter Env", "Density Env", "Output EQ"];

/// Which display mode bar view a parameter belongs to (None: always in the parameter bar).
pub fn view_of(id: u32) -> Option<usize> {
    match id {
        V_INIT | V_ATTACK | V_DECAY | V_END | DECAY_EXP | SHAPE_VA | VOL_ENV_ON => Some(0),
        F_INIT | F_ATTACK | F_MAX | F_DECAY | F_END | FILTER | F_MODE | F_RES | SHAPE_FA | SHAPE_FD => Some(1),
        INIT_DENS | END_DENS | RAMP_TIME | REFL_SHAPE | DENS_ENV_ON => Some(2),
        EQ_ON => Some(3),
        _ if (EQ_BASE..EQ_BASE + 18).contains(&id) => Some(3),
        _ => None,
    }
}

/// The view's On/Off parameter.
pub fn view_switch(view: usize) -> u32 {
    [VOL_ENV_ON, FILTER, DENS_ENV_ON, EQ_ON][view.min(3)]
}

/// An envelope's shape over the IR (0..1 in time) for the main display, `points` long, from
/// the parameter values `g`: 0 volume, 1 filter (cutoff level), 2 density.
pub fn envelope_curve(g: &dyn Fn(u32) -> f32, which: usize, points: usize) -> Vec<f32> {
    (0..points)
        .map(|i| {
            let t = i as f32 / (points.max(2) - 1) as f32;
            match which {
                0 => {
                    let (vi, va, vd, ve) = (g(V_INIT) / 100.0, g(V_ATTACK) * 0.5, g(V_DECAY).max(0.02), g(V_END) / 100.0);
                    if t < va {
                        vi + (1.0 - vi) * phase_shape(g(SHAPE_VA).round() as usize, t / va.max(1e-4))
                    } else {
                        let k = ((t - va) / (vd * (1.0 - va)).max(1e-4)).min(1.0);
                        match g(DECAY_EXP).round() as usize {
                            1 => ve.max(1e-3).powf(k),
                            kind => 1.0 + (ve - 1.0) * phase_shape(kind, k),
                        }
                    }
                }
                1 => {
                    let (fi, fa, fm, fd, fe) = (g(F_INIT) / 100.0, g(F_ATTACK) * 0.5, g(F_MAX) / 100.0, g(F_DECAY), g(F_END) / 100.0);
                    filter_level(fi, fa, fm, fd, fe, t, g(SHAPE_FA).round() as usize, g(SHAPE_FD).round() as usize)
                }
                _ => {
                    let (d0, d1, ramp) = (g(INIT_DENS) / 100.0, g(END_DENS).clamp(0.0, 1.0), g(RAMP_TIME).clamp(0.01, 1.0));
                    d0 + (d1 - d0) * (t / ramp).min(1.0)
                }
            }
        })
        .collect()
}

static BASE_PARAMS: [Param; 22] = [
    Param::new(DRY, "Output Dry", -96.0, 6.0, 0.0, Unit::Db),
    Param::new(WET, "Output Wet", -96.0, 6.0, -10.0, Unit::Db),
    Param::new(PREDELAY, "Predelay", 0.0, 250.0, 8.0, Unit::Ms),
    Param::new(LENGTH, "Length", 5.0, 100.0, 71.0, Unit::Percent),
    Param::new(REVERSE, "Reverse", 0.0, 1.0, 0.0, Unit::OnOff),
    Param::new(V_INIT, "Volume Init Level", 0.0, 100.0, 100.0, Unit::Percent),
    Param::new(V_ATTACK, "Volume Attack Time", 0.0, 1.0, 0.059, Unit::None),
    Param::new(V_DECAY, "Volume Decay Time", 0.0, 1.0, 1.0, Unit::None),
    Param::new(V_END, "Volume End Level", 0.0, 100.0, 30.0, Unit::Percent),
    Param::new(F_INIT, "Filter Init Level", 0.0, 100.0, 100.0, Unit::Percent),
    Param::new(F_ATTACK, "Filter Attack Time", 0.0, 1.0, 0.219, Unit::None),
    Param::new(F_MAX, "Filter Max Level", 0.0, 100.0, 100.0, Unit::Percent),
    Param::new(F_DECAY, "Filter Decay Time", 0.0, 1.0, 1.0, Unit::None),
    Param::new(F_END, "Filter End Level", 0.0, 100.0, 100.0, Unit::Percent),
    Param::new(FILTER, "Filter", 0.0, 1.0, 0.0, Unit::OnOff),
    Param::menu(F_MODE, "Filter Mode", MODES, 2.0),
    Param::new(F_RES, "Filter Resonance", 0.0, 100.0, 0.0, Unit::Percent),
    Param::new(SPREAD_LO, "Stereo Spread Low", 0.0, 1.0, 0.38, Unit::None),
    Param::new(INIT_DENS, "Init Density", 0.0, 100.0, 88.0, Unit::Percent),
    Param::new(END_DENS, "End Density", 0.0, 1.0, 1.0, Unit::None),
    Param::new(SIZE, "Size", 0.1, 2.0, 1.0, Unit::None),
    Param::new(SPREAD_HI, "Stereo Spread High", 0.0, 1.0, 1.0, Unit::None),
];

const EQ_DEFAULTS: [(f32, f32, f32); 6] = [(20.0, 0.0, 0.7), (200.0, 0.0, 0.7), (800.0, 0.0, 1.0), (3000.0, 0.0, 1.0), (8000.0, 0.0, 0.7), (20000.0, 0.0, 0.7)];
const EQ_NAMES: [&str; 6] = ["High Pass", "Low Shelf", "Parametric 1", "Parametric 2", "High Shelf", "Low Pass"];

static PARAMS: std::sync::LazyLock<Vec<Param>> = std::sync::LazyLock::new(|| {
    let mut v = BASE_PARAMS.to_vec();
    v.extend([
        Param::menu(IR_MODE, "IR Mode", &["Synthesized IR", "Sampled IR"], 0.0),
        Param::new(SAMPLED_IR, "Sampled IR", 0.0, 9999.0, 0.0, Unit::None),
        Param::menu(QUALITY, "Quality", &["Lo-Fi", "Low", "Medium", "High"], 3.0),
        Param::new(IR_OFFSET, "IR Offset", 0.0, 1000.0, 0.0, Unit::Ms),
        Param::menu(DECAY_EXP, "Volume Decay", SHAPES, 1.0),
        Param::menu(SHAPE_VA, "Volume Attack Shape", SHAPES, 0.0),
        Param::menu(SHAPE_FA, "Filter Attack Shape", SHAPES, 0.0),
        Param::menu(SHAPE_FD, "Filter Decay Shape", SHAPES, 0.0),
        Param::new(SEED, "IR Seed", 0.0, 1.0e6, 0.0, Unit::None).hide(),
        Param::new(LFE_REV, "LFE to Rev", -96.0, 0.0, -96.0, Unit::Db),
        Param::new(C_LEVEL, "C", -96.0, 6.0, 0.0, Unit::Db),
        Param::new(BAL, "Bal", 0.0, 1.0, 0.5, Unit::None),
        Param::new(BAL_BT, "Balance Bottom/Top", 0.0, 1.0, 0.5, Unit::None),
        Param::new(BAL_FR, "Balance Front/Rear", 0.0, 1.0, 0.5, Unit::None),
        Param::new(RAMP_TIME, "Density Ramp Time", 0.0, 1.0, 0.17, Unit::None),
        Param::new(REFL_SHAPE, "Reflection Shape", 0.0, 100.0, 50.0, Unit::Percent),
        Param::new(EQ_ON, "Output EQ", 0.0, 1.0, 0.0, Unit::OnOff),
    ]);
    for (b, (f, g, q)) in EQ_DEFAULTS.iter().enumerate() {
        let id = EQ_BASE + 3 * b as u32;
        let n = EQ_NAMES[b];
        v.push(Param::new(id, crate::kit::leak(format!("EQ {n} Freq")), 20.0, 20000.0, *f, Unit::Hz));
        if b == 0 || b == 5 {
            v.push(Param::menu(id + 1, crate::kit::leak(format!("EQ {n} Order")), &["6 dB/Oct", "12 dB/Oct", "18 dB/Oct", "24 dB/Oct"], 1.0));
        } else {
            v.push(Param::new(id + 1, crate::kit::leak(format!("EQ {n} Gain")), -24.0, 24.0, *g, Unit::Db));
        }
        v.push(Param::new(id + 2, crate::kit::leak(format!("EQ {n} Q")), 0.1, 10.0, *q, Unit::None));
    }
    v.extend([
        Param::new(VOL_COMP, "Volume Compensation", 0.0, 1.0, 1.0, Unit::OnOff),
        // the Input slider: 0 Stereo (top), 1 Mono (middle), 2 XStereo (bottom: left and right
        // swapped); positions between mix stereo and mono crossfeed
        Param::new(INPUT_MODE, "Input", 0.0, 2.0, 0.0, Unit::None),
        Param::new(PREDELAY_SYNC, "Predelay Sync", 0.0, 1.0, 0.0, Unit::OnOff),
        Param::new(XOVER, "X-Over", 50.0, 2000.0, 300.0, Unit::Hz),
        Param::new(LATENCY_COMP, "Latency Compensation", 0.0, 1.0, 0.0, Unit::OnOff),
        Param::new(VOL_ENV_ON, "Volume Env", 0.0, 1.0, 1.0, Unit::OnOff),
        Param::new(DENS_ENV_ON, "Density Env", 0.0, 1.0, 1.0, Unit::OnOff),
    ]);
    v
});

/// Where user impulse responses live: Studio's own folder (where Load IR copies them) and
/// ~/Music/Impulse Responses.
pub fn ir_folders() -> Vec<std::path::PathBuf> {
    let home = std::env::var_os("HOME").map(std::path::PathBuf::from);
    let cfg = std::env::var_os("XDG_CONFIG_HOME").map(std::path::PathBuf::from).or_else(|| home.as_ref().map(|h| h.join(".config")));
    let mut v = Vec::new();
    if let Some(c) = cfg {
        v.push(c.join("bramble-studio").join("impulse-responses"));
    }
    if let Some(h) = home {
        v.push(h.join("Music").join("Impulse Responses"));
    }
    v
}

/// The user's impulse responses (WAVE, AIFF, B-format; a discrete set once, by its `_L` file),
/// by name: the Sampled IR parameter is 1 + the index here.
pub fn user_irs() -> Vec<std::path::PathBuf> {
    let mut v: Vec<std::path::PathBuf> = ir_folders().into_iter().flat_map(|d| std::fs::read_dir(d).into_iter().flatten().flatten().map(|e| e.path())).filter(|p| crate::ir_files::is_ir_file(p) && crate::ir_files::listed(p)).collect();
    v.sort_by_key(|p| p.file_name().map(|n| n.to_ascii_lowercase()));
    v.dedup_by_key(|p| p.file_name().map(|n| n.to_owned()));
    v
}

/// Reads a WAVE or AIFF file (PCM 8/16/24/32-bit or 32/64-bit float): (left, right, rate). Mono
/// gives the same channel twice; more channels keep the first two.
pub fn read_wav(path: &std::path::Path) -> Option<(Vec<f32>, Vec<f32>, f32)> {
    let (mut c, rate, _) = crate::ir_files::read_channels(path)?;
    if c.is_empty() {
        return None;
    }
    c.truncate(2);
    let l = c.remove(0);
    let r = if c.is_empty() { l.clone() } else { c.remove(0) };
    Some((l, r, rate))
}

/// The synthesised space's natural length (s) at Length 100 %, Size 100 %.
const BASE_SECS: f32 = 2.6;
const MAX_SECS: f32 = 6.0;
/// Impulse-response energy (dB): matched so Wet -10 dB gives Logic's default level.
const IR_ENERGY_DB: f32 = 2.5;

/// One channel's reverb path: predelay, a convolver that runs at 1 / `div` of the sample rate
/// (Quality Low / Lo-Fi: far cheaper, which is what lets the IR be 2x / 4x as long), and the
/// delay that keeps the dry signal in step with the wet (the plug-in's latency).
struct Chan {
    conv: Convolver,
    pre: Delay,
    dry: Delay,
    acc: f32,
    n: usize,
    prev: f32,
    cur: f32,
}

impl Chan {
    fn new(taps: usize, pre_max: usize) -> Chan {
        Chan { conv: Convolver::new(taps), pre: Delay::new(pre_max), dry: Delay::new(16), acc: 0.0, n: 0, prev: 0.0, cur: 0.0 }
    }

    fn clear(&mut self) {
        self.conv.clear();
        self.pre.clear();
        self.dry.clear();
        (self.acc, self.n, self.prev, self.cur) = (0.0, 0, 0.0, 0.0);
    }

    /// The wet output for reverb input `x`.
    #[inline]
    fn wet(&mut self, x: f32, div: usize, pre_len: f32) -> f32 {
        self.pre.push(x);
        let a = self.pre.read(pre_len);
        if div <= 1 {
            return self.conv.run(a);
        }
        self.acc += a;
        self.n += 1;
        if self.n >= div {
            let y = self.conv.run(self.acc / div as f32);
            self.prev = self.cur;
            self.cur = y;
            self.acc = 0.0;
            self.n = 0;
        }
        self.prev + (self.cur - self.prev) * (self.n as f32 / div as f32)
    }

    /// The dry signal, delayed by the latency (`div` samples when the convolver runs slower).
    #[inline]
    fn dry(&mut self, x: f32, div: usize) -> f32 {
        self.dry.push(x);
        if div <= 1 { x } else { self.dry.read(div as f32) }
    }
}

pub struct SpaceConvolver {
    p: Values,
    rate: f32,
    ch: [Chan; 2],
    /// The surround instance's channels (built on first use) and the IR generation they hold.
    sur: Vec<Chan>,
    sur_gen: u32,
    ir_gen: u32,
    dec: Vec<f32>,
    taps: usize,
    div: usize,
    ir: [Vec<f32>; 2],
    ir_len: usize,
    pre_len: f32,
    dry: f32,
    wet: f32,
    bpm: f64,
    /// The loaded sample IR (at the engine rate, every channel), which one it is and its layout.
    sampled: Option<(usize, Vec<Vec<f32>>, crate::ir_files::Layout)>,
    /// Every channel of the shaped sampled IR (empty for a synthesized one) and its layout: the
    /// surround instance's speakers and a true stereo IR's cross paths come from here.
    xir: Vec<Vec<f32>>,
    xlayout: crate::ir_files::Layout,
    /// True stereo (a four-channel IR on a stereo instance): left in to right out, right in to
    /// left out.
    xs: Vec<Chan>,
    eq: [[Biquad; 8]; 2],
    eq_used: bool,
}

impl SpaceConvolver {
    pub fn new(rate: f32) -> SpaceConvolver {
        let taps = (MAX_SECS * rate) as usize;
        let max = taps * 4;
        let mut s = SpaceConvolver {
            p: Values::new(PARAMS.as_slice()),
            rate,
            ch: [Chan::new(taps, (0.26 * rate) as usize), Chan::new(taps, (0.26 * rate) as usize)],
            sur: Vec::new(),
            sur_gen: 0,
            ir_gen: 1,
            dec: vec![0.0; taps],
            taps,
            div: 1,
            ir: [vec![0.0; max], vec![0.0; max]],
            ir_len: 0,
            pre_len: 1.0,
            dry: 1.0,
            wet: 0.3,
            bpm: 120.0,
            sampled: None,
            xir: Vec::new(),
            xlayout: crate::ir_files::Layout::Plain,
            xs: Vec::new(),
            eq: [[Biquad::default(); 8]; 2],
            eq_used: false,
        };
        s.update();
        s
    }

    /// Builds the stereo response into `self.ir` (no allocation: the buffers are full size).
    /// Loads the chosen sample IR (resampled to the engine rate) when it changed.
    fn load_sampled(&mut self) {
        let want = self.p.get(SAMPLED_IR).round() as usize;
        if want == 0 {
            self.sampled = None;
            return;
        }
        if self.sampled.as_ref().is_some_and(|s| s.0 == want) {
            return;
        }
        let Some(path) = user_irs().get(want - 1).cloned() else {
            self.sampled = None;
            return;
        };
        self.sampled = crate::ir_files::load(&path).filter(|d| !d.ch.is_empty()).map(|d| {
            let ratio = d.rate / self.rate;
            let n = ((d.ch[0].len() as f32 / ratio) as usize).min(self.ir[0].len());
            let rs = |x: &[f32]| (0..n).map(|i| {
                let t = i as f32 * ratio;
                let k = t as usize;
                let f = t - k as f32;
                x.get(k).copied().unwrap_or(0.0) * (1.0 - f) + x.get(k + 1).copied().unwrap_or(0.0) * f
            }).collect::<Vec<f32>>();
            (want, d.ch.iter().map(|c| rs(c)).collect(), d.layout)
        });
    }

    /// Shapes the loaded sample IR into `self.ir`: IR Offset, Length × Size (Size resamples),
    /// the volume envelope (LIN / EXP decay), the filter envelope, Reverse.
    fn shape_sampled(&mut self) -> bool {
        let Some((_, src, layout)) = &self.sampled else { return false };
        let nc = src.len();
        let p = &self.p;
        let rate = self.rate;
        let off = (p.get(IR_OFFSET) * 0.001 * rate) as usize;
        let size = p.get(SIZE).clamp(0.1, 2.0) / quality_div(p.idx(QUALITY)) as f32;
        let avail = src[0].len().saturating_sub(off) as f32 / size;
        let n = ((avail * p.get(LENGTH) / 100.0) as usize).min(self.ir[0].len()).max(1);
        self.ir_len = n;
        let (vi, va, vd, ve) = (p.get(V_INIT) / 100.0, p.get(V_ATTACK), p.get(V_DECAY), p.get(V_END) / 100.0);
        let dkind = p.idx(DECAY_EXP);
        let exp = dkind == 1;
        let filter = p.on(FILTER);
        let vol_env = p.on(VOL_ENV_ON);
        let (fi, fa, fm, fd, fe) = (p.get(F_INIT) / 100.0, p.get(F_ATTACK), p.get(F_MAX) / 100.0, p.get(F_DECAY), p.get(F_END) / 100.0);
        let att_n = (va * 0.5 * n as f32) as usize;
        // Decay is a share of what the attack leaves: Attack + Decay is the IR length unless Decay is shortened
        let dec_n = (vd.max(0.02) * n.saturating_sub(att_n) as f32).max(1.0);
        let mut lp = vec![[0f32; 2]; nc];
        let mut out = vec![vec![0f32; n]; nc];
        for i in 0..n {
            let t = i as f32 / n as f32;
            let att = if i < att_n { vi + (1.0 - vi) * phase_shape(p.idx(SHAPE_VA), i as f32 / att_n.max(1) as f32) } else { 1.0 };
            let k = ((i.saturating_sub(att_n)) as f32 / dec_n).min(1.0);
            let vol = if !vol_env { 1.0 } else { att * if exp { (ve.max(1e-3)).powf(k) } else { 1.0 + (ve - 1.0) * phase_shape(dkind, k) } };
            let cut = if filter {
                let fa_n = fa * 0.5;
                let lvl = filter_level(fi, fa_n, fm, fd, fe, t, p.idx(SHAPE_FA), p.idx(SHAPE_FD));
                40.0 * (20000.0f32 / 40.0).powf(lvl.clamp(0.0, 1.0))
            } else {
                rate * 0.49
            };
            let g = 1.0 - (-crate::util::TAU * cut.min(rate * 0.45) / rate).exp();
            for c in 0..nc {
                let pos = off as f32 + i as f32 * size;
                let k0 = pos as usize;
                let fr = pos - k0 as f32;
                let x = src[c].get(k0).copied().unwrap_or(0.0) * (1.0 - fr) + src[c].get(k0 + 1).copied().unwrap_or(0.0) * fr;
                let mut y = x * vol;
                if filter {
                    lp[c][0] += g * (y - lp[c][0]);
                    lp[c][1] += g * (lp[c][0] - lp[c][1]);
                    y = lp[c][1];
                }
                out[c][i] = y;
            }
        }
        if p.on(REVERSE) {
            out.iter_mut().for_each(|c| c.reverse());
        }
        // the stereo pair: mono twice, stereo, a true stereo IR's direct paths, a surround IR's
        // left and right, a B-format IR decoded at +-30 degrees
        use crate::ir_files::{self as irf, Layout};
        let pair: [Vec<f32>; 2] = match layout {
            Layout::FourChannel => [out[0].clone(), out[3].clone()],
            l => [irf::for_speaker(&out, l, None, lg_dsp::surround::Ch::L), irf::for_speaker(&out, l, None, lg_dsp::surround::Ch::R)],
        };
        for (c, x) in pair.iter().enumerate() {
            self.ir[c][..n].copy_from_slice(&x[..n]);
            self.ir[c][n..].fill(0.0);
        }
        self.xlayout = layout.clone();
        self.xir = out;
        true
    }

    /// Quality: Lo-Fi (a quarter of the rate), Low (half), Medium / High (full).
    fn apply_quality(&mut self) {
        let q = self.p.idx(QUALITY);
        if q >= 2 {
            return;
        }
        let n = self.ir_len;
        let div = if q == 0 { 4 } else { 2 };
        let c = Coefs::lowpass(self.rate, self.rate * 0.45 / div as f32, 0.707);
        for ch in self.ir.iter_mut().chain(self.xir.iter_mut()) {
            let mut b = Biquad::new(c);
            let mut b2 = Biquad::new(c);
            let n = n.min(ch.len());
            for v in ch[..n].iter_mut() {
                *v = b2.run(b.run(*v));
            }
        }
    }

    fn normalise(&mut self) {
        let n = self.ir_len;
        let e: f64 = self.ir.iter().map(|ch| ch[..n].iter().map(|v| (*v as f64).powi(2)).sum::<f64>()).sum::<f64>() / 2.0;
        let g = (db(IR_ENERGY_DB) as f64 / e.max(1e-20).sqrt()) as f32;
        for c in 0..2 {
            self.ir[c][..n].iter_mut().for_each(|v| *v *= g);
        }
        for c in self.xir.iter_mut() {
            c.iter_mut().for_each(|v| *v *= g);
        }
    }

    fn update_eq(&mut self) {
        let p = &self.p;
        let c = if p.on(EQ_ON) { eq_coefs(&|id| p.get(id), self.rate) } else { [Coefs::THRU; 8] };
        self.eq_used = c.iter().any(|x| *x != Coefs::THRU);
        for ch in self.eq.iter_mut() {
            for (k, b) in ch.iter_mut().enumerate() {
                b.c = c[k];
            }
        }
    }

    fn synthesise(&mut self) {
        self.xir.clear();
        self.xlayout = crate::ir_files::Layout::Plain;
        if self.p.idx(IR_MODE) == 1 {
            self.load_sampled();
            if self.shape_sampled() {
                self.apply_quality();
                if self.p.on(VOL_COMP) {
                    self.normalise();
                }
                return;
            }
        }
        self.synthesise_space();
        self.apply_quality();
    }

    fn synthesise_space(&mut self) {
        let p = &self.p;
        let rate = self.rate;
        // a lower Quality plays the same IR at a lower rate: Low is twice, Lo-Fi four times as
        // long at the same Size (Size can win the length back)
        let div = quality_div(p.idx(QUALITY)) as f32;
        let secs = (BASE_SECS * p.get(LENGTH) / 100.0 * p.get(SIZE) * div).clamp(0.05, MAX_SECS * div);
        let n = ((secs * rate) as usize).min(self.ir[0].len());
        self.ir_len = n;
        // Volume Env off: no attack, a plain fall over the whole length (the room's own decay)
        let (vi, va, vd, ve) = if p.on(VOL_ENV_ON) { (p.get(V_INIT) / 100.0, p.get(V_ATTACK), p.get(V_DECAY), p.get(V_END) / 100.0) } else { (1.0, 0.0, 1.0, 0.3) };
        let (fi, fa, fm, fd, fe) = (p.get(F_INIT) / 100.0, p.get(F_ATTACK), p.get(F_MAX) / 100.0, p.get(F_DECAY), p.get(F_END) / 100.0);
        let filter = p.on(FILTER);
        let mode = p.idx(F_MODE);
        let res = p.get(F_RES) / 100.0;
        // Density Env off: full density from the start
        let (d0, d1) = if p.on(DENS_ENV_ON) { (p.get(INIT_DENS) / 100.0, p.get(END_DENS).clamp(0.0, 1.0)) } else { (1.0, 1.0) };
        let (s_lo, s_hi) = (p.get(SPREAD_LO).clamp(0.0, 1.0), p.get(SPREAD_HI).clamp(0.0, 1.0));
        let att_n = (va * 0.5 * secs * rate) as usize;
        // decay: the volume falls by ~60 dB over (decay time x length), ending at End Level
        let dec_n = ((vd.max(0.02)) * n.saturating_sub(att_n) as f32).max(1.0);
        let seed = p.get(SEED) as u32;
        let mix = seed.wrapping_mul(0x9e37_79b1);
        let mut nz = [Noise(0x1234_5678 ^ mix), Noise(0x9abc_def1 ^ mix.rotate_left(7)), Noise(0x0f0f_1357 ^ mix.rotate_left(13))];
        // state of the per-channel time-varying filters and the low/high split for the spread
        let mut lp_state = [[0.0f32; 4]; 2];
        let mut split = [0.0f32; 3];
        let split_a = 1.0 - (-crate::util::TAU * p.get(XOVER) / rate).exp();
        let ramp = p.get(RAMP_TIME).clamp(0.01, 1.0);
        let dkind = p.idx(DECAY_EXP);
        // Reflection Shape: steeper early clusters (sharper reflections) at higher values
        let shape = 0.5 + p.get(REFL_SHAPE) / 100.0;
        for i in 0..n {
            let t = i as f32 / n as f32;
            // volume envelope: attack from the initial level, then an exponential fall that
            // reaches a tenth of End Level when the decay time is over (and keeps falling), with a
            // short fade at the very end
            let att = if i < att_n { vi + (1.0 - vi) * phase_shape(p.idx(SHAPE_VA), i as f32 / att_n.max(1) as f32) } else { 1.0 };
            let k = (i.saturating_sub(att_n)) as f32 / dec_n;
            let floor = (ve * 0.1).max(1e-3);
            let tailfade = 1.0 - ((t - 0.85).max(0.0) / 0.15).min(1.0);
            let fall = match dkind {
                1 => floor.powf(k),
                0 => (1.0 - k * (1.0 - floor)).max(0.0),
                kind => 1.0 - phase_shape(kind, k) * (1.0 - floor),
            };
            let vol = att * fall * tailfade;
            // density: early on, only some samples carry reflections (energy kept the same)
            let dens = d0 + (d1 - d0) * (t / ramp).min(1.0);
            let sparse = (dens * dens * dens).max(0.002);
            let keep = (nz[2].next() * 0.5 + 0.5) < sparse;
            let mut e = [0.0f32; 3];
            for (c, v) in e.iter_mut().enumerate() {
                let r = nz[c].next();
                *v = if keep { r.signum() * r.abs().powf(1.0 / shape) / sparse.sqrt() } else { 0.0 };
            }
            // stereo: below 300 Hz mix towards the common (mono) noise by (1 - spread low),
            // above by (1 - spread high)
            let mut out = [0.0f32; 2];
            split[2] += split_a * (e[2] - split[2]);
            for c in 0..2 {
                split[c] += split_a * (e[c] - split[c]);
                let lo = split[c] * s_lo + split[2] * (1.0 - s_lo);
                let hi = (e[c] - split[c]) * s_hi + (e[2] - split[2]) * (1.0 - s_hi);
                out[c] = (lo + hi) * vol;
            }
            // natural air absorption: the tail darkens with time
            let mut cut = (7000.0 * (1.0 - 0.8 * t)).max(1200.0);
            if filter {
                let fa_n = fa * 0.5;
                let lvl = filter_level(fi, fa_n, fm, fd, fe, t, p.idx(SHAPE_FA), p.idx(SHAPE_FD));
                cut = 40.0 * (20000.0f32 / 40.0).powf(lvl.clamp(0.0, 1.0));
            }
            let g = 1.0 - (-crate::util::TAU * cut.min(rate * 0.45) / rate).exp();
            for c in 0..2 {
                let s = &mut lp_state[c];
                let x = out[c];
                let y = if filter {
                    // resonance: feed back the band-pass difference
                    let fb = res * 3.5 * (s[1] - s[2]);
                    s[0] += g * (x - fb - s[0]);
                    s[1] += g * (s[0] - s[1]);
                    s[2] += g * (s[1] - s[2]);
                    s[3] += g * (s[2] - s[3]);
                    match mode {
                        0 => x - s[1],
                        1 => s[0] - s[1],
                        2 => s[0],
                        3 => s[1],
                        _ => s[3],
                    }
                } else {
                    s[0] += g * (x - s[0]);
                    s[0]
                };
                self.ir[c][i] = y;
            }
        }
        for c in 0..2 {
            for v in self.ir[c][n..].iter_mut() {
                *v = 0.0;
            }
            if p.on(REVERSE) {
                self.ir[c][..n].reverse();
            }
        }
        // normalise the energy (left and right together)
        let e: f64 = self.ir.iter().map(|ch| ch[..n].iter().map(|v| (*v as f64).powi(2)).sum::<f64>()).sum::<f64>() / 2.0;
        let g = (db(IR_ENERGY_DB) as f64 / e.max(1e-20).sqrt()) as f32;
        for c in 0..2 {
            self.ir[c][..n].iter_mut().for_each(|v| *v *= g);
        }
    }

    fn update(&mut self) {
        self.synthesise();
        self.update_eq();
        self.div = quality_div(self.p.idx(QUALITY));
        for c in 0..2 {
            Self::load_chan(&mut self.ch[c], &self.ir[c][..self.ir_len], self.div, &mut self.dec);
        }
        // true stereo: the cross paths (left in to right out, right in to left out)
        if self.true_stereo() {
            while self.xs.len() < 2 {
                self.xs.push(Chan::new(self.taps, (0.26 * self.rate) as usize));
            }
            for (k, src) in [1usize, 2].into_iter().enumerate() {
                let n = self.ir_len.min(self.xir[src].len());
                Self::load_chan(&mut self.xs[k], &self.xir[src][..n], self.div, &mut self.dec);
            }
        } else {
            self.xs.clear();
        }
        self.ir_gen = self.ir_gen.wrapping_add(1);
        let mut pre_ms = self.p.get(PREDELAY);
        if self.p.on(PREDELAY_SYNC) {
            // the nearest of 1/128 … 1/8 notes at the tempo
            let beat_ms = 60000.0 / self.bpm as f32;
            let notes = [beat_ms / 32.0, beat_ms / 16.0, beat_ms / 8.0, beat_ms / 4.0, beat_ms / 2.0];
            pre_ms = notes.iter().copied().filter(|v| *v <= 250.0).min_by(|a, b| (a - pre_ms).abs().partial_cmp(&(b - pre_ms).abs()).unwrap()).unwrap_or(pre_ms);
        }
        self.pre_len = (pre_ms * 0.001 * self.rate).max(1.0);
        self.dry = if self.p.get(DRY) <= -95.9 { 0.0 } else { db(self.p.get(DRY)) };
        self.wet = if self.p.get(WET) <= -95.9 { 0.0 } else { db(self.p.get(WET)) };
    }

    /// A four-channel IR on a stereo instance: true stereo.
    fn true_stereo(&self) -> bool {
        self.xir.len() == 4 && self.xlayout == crate::ir_files::Layout::FourChannel
    }

    /// Loads `ir` into a channel's convolver, summed down to the slower rate when `div` > 1.
    fn load_chan(ch: &mut Chan, ir: &[f32], div: usize, dec: &mut [f32]) {
        if div <= 1 {
            ch.conv.load(ir);
            return;
        }
        let m = (ir.len().div_ceil(div)).min(dec.len());
        for (j, d) in dec[..m].iter_mut().enumerate() {
            *d = ir[j * div..((j + 1) * div).min(ir.len())].iter().sum();
        }
        ch.conv.load(&dec[..m]);
    }

    fn clear(&mut self) {
        for c in self.ch.iter_mut().chain(self.sur.iter_mut()).chain(self.xs.iter_mut()) {
            c.clear();
        }
    }

    fn tail_secs(&self) -> f32 {
        self.ir_len as f32 / self.rate + self.p.get(PREDELAY) * 0.001
    }
}

impl lg_dsp::Effect for SpaceConvolver {
    fn set_tempo(&mut self, bpm: f64) {
        if (bpm - self.bpm).abs() > 1e-6 {
            self.bpm = bpm.max(1.0);
            if self.p.on(PREDELAY_SYNC) {
                self.update();
            }
        }
    }
    fn readouts(&self) -> Vec<(&'static str, f32)> {
        vec![("IR Length", self.ir_len as f32 / self.rate), ("Sampled IR Loaded", self.sampled.is_some() as u8 as f32)]
    }
    fn curve(&self, name: &str) -> Vec<f32> {
        if name != "ir" {
            return Vec::new();
        }
        // the response's envelope at 400 points (peak per bin, both channels)
        let n = self.ir_len.max(1);
        (0..400).map(|k| {
            let (a, b) = (k * n / 400, ((k + 1) * n / 400).max(k * n / 400 + 1).min(n));
            self.ir[0][a..b].iter().chain(&self.ir[1][a..b]).fold(0.0f32, |m, v| m.max(v.abs()))
        }).collect()
    }
    fn latency(&self) -> usize {
        if self.div > 1 { self.div } else { 0 }
    }
    fn process(&mut self, left: &mut [f32], right: &mut [f32]) {
        let n = left.len().min(right.len());
        let c = (self.p.get(INPUT_MODE) * 0.5).clamp(0.0, 1.0);
        let div = self.div;
        for i in 0..n {
            let (il, ir) = input_mix(left[i], right[i], c);
            let mut wl = self.ch[0].wet(il, div, self.pre_len);
            let mut wr = self.ch[1].wet(ir, div, self.pre_len);
            if let [lr, rl] = &mut self.xs[..] {
                wr += lr.wet(il, div, self.pre_len);
                wl += rl.wet(ir, div, self.pre_len);
            }
            if self.eq_used {
                for k in 0..8 {
                    wl = self.eq[0][k].run(wl);
                    wr = self.eq[1][k].run(wr);
                }
            }
            left[i] = self.ch[0].dry(left[i], div) * self.dry + wl * self.wet;
            right[i] = self.ch[1].dry(right[i], div) * self.dry + wr * self.wet;
        }
    }
    /// Surround: every channel but the LFE has its own reverb path (left-side channels use the
    /// response's left, the others its right); the source LFE feeds all reverb inputs by LFE to
    /// Rev; the reverb output has no LFE; C, Bal (or Bottom/Top and Front/Rear) scale the output.
    fn process_surround(&mut self, chans: &mut Vec<Vec<f32>>, layout: &mut Vec<lg_dsp::surround::Ch>) -> bool {
        use lg_dsp::surround::Ch;
        let n = chans.first().map_or(0, |c| c.len());
        if self.sur.len() != chans.len() {
            self.sur = (0..chans.len()).map(|_| Chan::new(self.taps, (0.26 * self.rate) as usize)).collect();
            self.sur_gen = 0;
        }
        if self.sur_gen != self.ir_gen {
            // (a surround, discrete or B-format IR: each speaker its own response)
            let bed = lg_dsp::surround::Format::ALL.into_iter().find(|f| f.channels() == layout.as_slice());
            let own = !self.xir.is_empty() && self.xlayout != crate::ir_files::Layout::Plain;
            for (k, ch) in self.sur.iter_mut().enumerate() {
                if own && let Some(&c) = layout.get(k) {
                    let x = crate::ir_files::for_speaker(&self.xir, &self.xlayout, bed, c);
                    let n = self.ir_len.min(x.len());
                    Self::load_chan(ch, &x[..n], self.div, &mut self.dec);
                    continue;
                }
                let side = usize::from(!matches!(layout.get(k), Some(Ch::L | Ch::Lc | Ch::Lm | Ch::Ls | Ch::Lt | Ch::Lts | Ch::Ltm)));
                Self::load_chan(ch, &self.ir[side][..self.ir_len], self.div, &mut self.dec);
            }
            self.sur_gen = self.ir_gen;
        }
        let div = self.div;
        let height = layout.iter().any(|c| c.height());
        let lfe_in = if self.p.get(LFE_REV) <= -95.9 { 0.0 } else { db(self.p.get(LFE_REV)) };
        let c_gain = if self.p.get(C_LEVEL) <= -95.9 { 0.0 } else { db(self.p.get(C_LEVEL)) };
        let gains: Vec<f32> = layout.iter().map(|ch| if *ch == Ch::C { c_gain } else { balance_gain(*ch, height, self.p.get(BAL), self.p.get(BAL_BT), self.p.get(BAL_FR)) }).collect();
        let lfe = layout.iter().position(|c| *c == Ch::Lfe);
        for i in 0..n {
            let l = lfe.map_or(0.0, |k| chans[k][i]) * lfe_in;
            for k in 0..chans.len() {
                let x = chans[k][i];
                let dry = self.sur[k].dry(x, div) * self.dry;
                if Some(k) == lfe {
                    chans[k][i] = dry;
                    continue;
                }
                let w = self.sur[k].wet(x + l, div, self.pre_len);
                chans[k][i] = dry + w * self.wet * gains[k];
            }
        }
        true
    }
}

plugin_impl!(SpaceConvolver);

#[cfg(test)]
mod tests {
    use super::*;
    use lg_dsp::{Effect, Plugin};

    fn wav16(path: &std::path::Path, x: &[f32], rate: u32) {
        let mut b = Vec::new();
        let data = x.len() * 2;
        b.extend(b"RIFF");
        b.extend(((36 + data) as u32).to_le_bytes());
        b.extend(b"WAVEfmt ");
        b.extend(16u32.to_le_bytes());
        b.extend(1u16.to_le_bytes());
        b.extend(1u16.to_le_bytes());
        b.extend(rate.to_le_bytes());
        b.extend((rate * 2).to_le_bytes());
        b.extend(2u16.to_le_bytes());
        b.extend(16u16.to_le_bytes());
        b.extend(b"data");
        b.extend((data as u32).to_le_bytes());
        for v in x {
            b.extend(((v.clamp(-1.0, 1.0) * 32767.0) as i16).to_le_bytes());
        }
        std::fs::write(path, b).unwrap();
    }

    fn impulse_response(s: &mut SpaceConvolver, n: usize) -> Vec<f32> {
        let mut l = vec![0.0; n];
        l[0] = 1.0;
        let mut r = l.clone();
        s.process(&mut l, &mut r);
        l
    }

    #[test]
    fn sampled_ir_is_used_with_offset_and_size() {
        let dir = std::env::temp_dir().join(format!("lgfx-ir-{}", std::process::id()));
        let folder = dir.join("bramble-studio").join("impulse-responses");
        std::fs::create_dir_all(&folder).unwrap();
        // a 24 kHz file with one spike at 0.1 s: resampled to 48 kHz it lands at 4800
        let mut x = vec![0.0; 12000];
        x[2400] = 0.9;
        wav16(&folder.join("spike.wav"), &x, 24000);
        unsafe { std::env::set_var("XDG_CONFIG_HOME", &dir) };
        let mut s = SpaceConvolver::new(48000.0);
        for (id, v) in [(DRY, -96.0), (WET, 0.0), (PREDELAY, 0.0), (V_INIT, 100.0), (V_END, 100.0), (LENGTH, 100.0), (VOL_COMP, 0.0), (IR_MODE, 1.0), (SAMPLED_IR, 1.0)] {
            s.set(id, v);
        }
        assert_eq!(s.readouts()[1].1, 1.0);
        let y = impulse_response(&mut s, 20000);
        let at = (0..20000).max_by(|a, b| y[*a].abs().partial_cmp(&y[*b].abs()).unwrap()).unwrap();
        assert!((at as i64 - 4801).abs() <= 2, "{at}");
        // Size 200 %: reads the file twice as fast, so the spike comes at half the time
        s.set(SIZE, 2.0);
        s.reset();
        let y = impulse_response(&mut s, 20000);
        let at2 = (0..20000).max_by(|a, b| y[*a].abs().partial_cmp(&y[*b].abs()).unwrap()).unwrap();
        assert!((at2 as i64 - 2401).abs() <= 2, "{at2}");
        // IR Offset 50 ms moves it earlier by 2400 at Size 100 %
        s.set(SIZE, 1.0);
        s.set(IR_OFFSET, 50.0);
        s.reset();
        let y = impulse_response(&mut s, 20000);
        let at3 = (0..20000).max_by(|a, b| y[*a].abs().partial_cmp(&y[*b].abs()).unwrap()).unwrap();
        assert!((at3 as i64 - 2401).abs() <= 2, "{at3}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn display_mode_bar_switches_turn_envelopes_off() {
        // Volume Env off: a slow attack no longer holds back the start
        let mut s = SpaceConvolver::new(48000.0);
        s.set(DRY, -96.0);
        s.set(V_INIT, 0.0);
        s.set(V_ATTACK, 1.0);
        let early = |y: &[f32]| y[..2400].iter().map(|v| v * v).sum::<f32>() / y.iter().map(|v| v * v).sum::<f32>().max(1e-12);
        let a = early(&impulse_response(&mut s, 48000));
        s.set(VOL_ENV_ON, 0.0);
        s.reset();
        let b = early(&impulse_response(&mut s, 48000));
        assert!(b > a * 2.0, "{a} {b}");
        // Density Env off: the start is as dense as the rest
        let mut s = SpaceConvolver::new(48000.0);
        s.set(DRY, -96.0);
        s.set(INIT_DENS, 0.0);
        s.set(RAMP_TIME, 1.0);
        let zeros = |y: &[f32]| y[100..2500].iter().filter(|v| v.abs() < 1e-7).count();
        let za = zeros(&impulse_response(&mut s, 4800));
        s.set(DENS_ENV_ON, 0.0);
        s.reset();
        let zb = zeros(&impulse_response(&mut s, 4800));
        assert!(zb < za, "{za} {zb}");
        // the views own their parameters; Filter Env On/Off is the filter's switch
        assert_eq!(view_of(V_DECAY), Some(0));
        assert_eq!(view_of(F_RES), Some(1));
        assert_eq!(view_of(INIT_DENS), Some(2));
        assert_eq!(view_of(EQ_BASE + 4), Some(3));
        assert_eq!(view_of(WET), None);
        assert_eq!(view_switch(1), FILTER);
        let g = |id: u32| PARAMS.iter().find(|p| p.id == id).map_or(0.0, |p| p.default);
        let c = envelope_curve(&g, 0, 50);
        assert_eq!(c.len(), 50);
        assert!(c[49] < c[10]);
    }

    #[test]
    fn synthesized_length_follows_length_and_size() {
        let mut s = SpaceConvolver::new(48000.0);
        let a = s.readouts()[0].1;
        s.set(SIZE, 0.5);
        let b = s.readouts()[0].1;
        assert!((a / b - 2.0).abs() < 0.05, "{a} {b}");
    }

    #[test]
    fn output_eq_low_pass_darkens_the_tail() {
        let mut s = SpaceConvolver::new(48000.0);
        s.set(DRY, -96.0);
        let energy_hi = |y: &[f32]| y.windows(2).map(|w| (w[1] - w[0]).powi(2)).sum::<f32>();
        let a = energy_hi(&impulse_response(&mut s, 48000));
        s.set(EQ_ON, 1.0);
        s.set(EQ_BASE + 15, 1000.0);
        s.reset();
        let b = energy_hi(&impulse_response(&mut s, 48000));
        assert!(b < a * 0.2, "{a} {b}");
    }

    #[test]
    fn nodes_drag_back_to_their_values() {
        let s = SpaceConvolver::new(48000.0);
        let g = |id: u32| s.p.get(id);
        for view in 0..3 {
            for n in nodes(&g, view) {
                // dragging a node to where it is gives its own values back
                for (id, v) in drag_node(&n, n.t, n.level, 0) {
                    assert!((v - g(id)).abs() < 1e-3, "view {view} {id}: {v} vs {}", g(id));
                }
            }
        }
        // the Decay / End Level node sets two fields at once; Command-drag keeps to one
        let n = nodes(&g, 0)[2];
        assert_eq!(drag_node(&n, 0.5, 0.2, 0).len(), 2);
        assert_eq!(drag_node(&n, 0.5, 0.2, 1).iter().map(|x| x.0).collect::<Vec<_>>(), vec![V_DECAY]);
        assert_eq!(drag_node(&n, 0.5, 0.2, 2), vec![(V_END, 20.0)]);
        // Density: Ramp Time / End Density
        let d = nodes(&g, 2)[1];
        assert_eq!(drag_node(&d, 0.4, 0.5, 0), vec![(RAMP_TIME, 0.4), (END_DENS, 0.5)]);
    }

    #[test]
    fn input_slider_and_resets() {
        // Stereo, Mono (both sides the sum), XStereo (swapped), in between a crossfeed
        assert_eq!(input_mix(1.0, 0.0, 0.0), (1.0, 0.0));
        assert_eq!(input_mix(1.0, 0.0, 0.5), (0.5, 0.5));
        assert_eq!(input_mix(1.0, 0.0, 1.0), (0.0, 1.0));
        assert_eq!(input_mix(1.0, 0.0, 0.25), (0.75, 0.25));
        let mut s = SpaceConvolver::new(48000.0);
        s.set(INPUT_MODE, 2.0);
        let (mut l, mut r) = (vec![0.0f32; 4800], vec![0.0f32; 4800]);
        l[0] = 1.0;
        s.set(DRY, -96.0);
        s.process(&mut l, &mut r);
        let (el, er): (f32, f32) = (l.iter().map(|x| x * x).sum(), r.iter().map(|x| x * x).sum());
        assert!(er > 10.0 * el, "{el} {er}");
        // the Action menu's resets give the defaults of the shown envelope / every envelope / the EQ
        let v = defaults_of(&view_params(0));
        assert!(v.contains(&(V_END, 30.0)) && v.len() == 6);
        assert!(init_envelopes().iter().any(|x| x.0 == F_END) && init_envelopes().iter().all(|x| view_of(x.0).is_some_and(|v| v < 3)));
        assert_eq!(defaults_of(&view_params(3)).len(), 18);
    }

    #[test]
    fn output_eq_response_and_ir_format() {
        let mut s = SpaceConvolver::new(48000.0);
        s.set(EQ_BASE + 3 * 2 + 1, 12.0);
        let g = |id: u32| s.p.get(id);
        let r = eq_response_db(&g, 48000.0, &[800.0, 100.0], None);
        assert!((r[0] - 12.0).abs() < 0.5 && r[1].abs() < 2.0, "{r:?}");
        let b = eq_response_db(&g, 48000.0, &[800.0], Some(2));
        assert!((b[0] - 12.0).abs() < 0.5);
        assert!(eq_response_db(&g, 48000.0, &[800.0], Some(1))[0].abs() < 0.1);
        let dir = std::env::temp_dir().join(format!("sd-fmt-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let f = dir.join("m.wav");
        wav16(&f, &[0.0; 100], 48000);
        assert_eq!(ir_format(&f), "Mono");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A Space Convolver with a sampled IR of these channels (spikes at the given frames).
    fn with_ir(spikes: &[usize], layout: crate::ir_files::Layout) -> SpaceConvolver {
        let mut s = SpaceConvolver::new(48000.0);
        for (id, v) in [(DRY, -96.0), (WET, 0.0), (PREDELAY, 0.0), (V_INIT, 100.0), (V_END, 100.0), (LENGTH, 100.0), (VOL_COMP, 0.0), (SAMPLED_IR, 1.0)] {
            s.set(id, v);
        }
        let chans = spikes.iter().map(|&k| {
            let mut x = vec![0.0f32; 4800];
            x[k] = 0.9;
            x
        });
        s.sampled = Some((1, chans.collect(), layout));
        s.set(IR_MODE, 1.0);
        s
    }

    fn peak(y: &[f32]) -> usize {
        (0..y.len()).max_by(|a, b| y[*a].abs().partial_cmp(&y[*b].abs()).unwrap()).unwrap()
    }

    #[test]
    fn a_four_channel_ir_runs_true_stereo() {
        let mut s = with_ir(&[100, 200, 300, 400], crate::ir_files::Layout::FourChannel);
        assert!(s.true_stereo());
        // left in: left out by LL, right out by LR
        let (mut l, mut r) = (vec![0.0f32; 4800], vec![0.0f32; 4800]);
        l[0] = 1.0;
        s.process(&mut l, &mut r);
        assert!((peak(&l) as i64 - 101).abs() <= 2 && (peak(&r) as i64 - 201).abs() <= 2, "{} {}", peak(&l), peak(&r));
        // right in: left out by RL, right out by RR
        s.reset();
        let (mut l, mut r) = (vec![0.0f32; 4800], vec![0.0f32; 4800]);
        r[0] = 1.0;
        s.process(&mut l, &mut r);
        assert!((peak(&l) as i64 - 301).abs() <= 2 && (peak(&r) as i64 - 401).abs() <= 2, "{} {}", peak(&l), peak(&r));
        // a stereo IR is not true stereo
        assert!(!with_ir(&[100, 200], crate::ir_files::Layout::Plain).true_stereo());
    }

    #[test]
    fn a_surround_ir_gives_each_speaker_its_own_response() {
        use lg_dsp::surround::{Ch, Format};
        // a 5.1 file in WAVE order: L R C LFE Ls Rs
        let order = crate::ir_files::file_order(6).unwrap();
        let mut s = with_ir(&[100, 200, 500, 50, 700, 900], crate::ir_files::Layout::Speakers(order));
        let mut layout = Format::S51.channels().to_vec();
        let mut chans = vec![vec![0.0f32; 4800]; 6];
        for c in [Ch::C, Ch::Ls] {
            chans[Format::S51.index(c).unwrap()][0] = 1.0;
        }
        assert!(s.process_surround(&mut chans, &mut layout));
        let at = |c: Ch| peak(&chans[Format::S51.index(c).unwrap()]) as i64;
        assert!((at(Ch::C) - 501).abs() <= 2, "{}", at(Ch::C));
        assert!((at(Ch::Ls) - 701).abs() <= 2, "{}", at(Ch::Ls));
        assert!(chans[Format::S51.index(Ch::Lfe).unwrap()].iter().all(|x| *x == 0.0));
    }

    #[test]
    fn mono_input_sums() {
        let mut s = SpaceConvolver::new(48000.0);
        s.set(INPUT_MODE, 1.0);
        s.set(DRY, -96.0);
        let mut l = vec![0.0; 4800];
        let mut r = vec![0.0; 4800];
        l[0] = 1.0;
        s.process(&mut l, &mut r);
        assert!(r.iter().any(|v| v.abs() > 1e-4));
    }

    #[test]
    fn curve_shapes_seed_and_quality() {
        use lg_dsp::Plugin;
        assert!(phase_shape(1, 0.5) < 0.5 && phase_shape(2, 0.5) > 0.5 && (phase_shape(3, 0.5) - 0.5).abs() < 1e-6);
        assert_eq!((phase_shape(0, 0.0), phase_shape(2, 1.0)), (0.0, 1.0));
        let mut s = SpaceConvolver::new(48000.0);
        let a = impulse_response(&mut s, 4800);
        s.set(SEED, 12345.0);
        let b = impulse_response(&mut s, 4800);
        assert!(a.iter().zip(&b).any(|(x, y)| (x - y).abs() > 1e-6), "a new seed gives new reflections");
        s.set(V_ATTACK, 1.0);
        s.set(V_INIT, 0.0);
        s.set(SHAPE_VA, 2.0);
        assert!(s.get(SHAPE_VA) == 2.0);
        let g = |id: u32| s.p.get(id);
        assert_ne!(envelope_curve(&g, 0, 50), envelope_curve(&|id| if id == SHAPE_VA { 0.0 } else { s.p.get(id) }, 0, 50));
        // Low / Lo-Fi: latency, and a longer IR allowed
        s.set(QUALITY, 3.0);
        s.set(LENGTH, 400.0);
        s.set(SIZE, 2.0);
        let full = s.ir_len;
        assert_eq!(lg_dsp::Effect::latency(&s), 0);
        s.set(QUALITY, 0.0);
        assert_eq!(lg_dsp::Effect::latency(&s), 4);
        assert!(s.ir_len > full, "Lo-Fi fits a longer IR: {} vs {full}", s.ir_len);
        s.set(QUALITY, 1.0);
        assert_eq!(lg_dsp::Effect::latency(&s), 2);
    }

    #[test]
    fn lo_fi_still_reverberates() {
        let mut s = SpaceConvolver::new(48000.0);
        s.set(QUALITY, 0.0);
        let out = impulse_response(&mut s, 9600);
        assert!(out[4..].iter().any(|v| v.abs() > 1e-5));
    }

    #[test]
    fn surround_balance_and_lfe() {
        use lg_dsp::surround::Ch;
        use lg_dsp::Effect;
        assert_eq!(balance_gain(Ch::Ls, false, 1.0, 0.5, 0.5), 0.0);
        assert_eq!(balance_gain(Ch::L, false, 0.0, 0.5, 0.5), 0.0);
        assert_eq!(balance_gain(Ch::C, false, 0.0, 0.5, 0.5), 1.0);
        assert_eq!(balance_gain(Ch::Lm, false, 0.0, 0.5, 0.5), 1.0);
        assert_eq!(balance_gain(Ch::Lt, true, 0.5, 0.0, 0.5), 0.0);
        assert_eq!(balance_gain(Ch::L, true, 0.5, 1.0, 0.5), 0.0);
        assert_eq!(balance_gain(Ch::Ls, true, 0.5, 0.5, 1.0), 0.0);
        let mut s = SpaceConvolver::new(48000.0);
        s.set(DRY, -96.0);
        let mut layout = lg_dsp::surround::Format::S51.channels().to_vec();
        let mut ch: Vec<Vec<f32>> = (0..6).map(|_| vec![0.0; 4800]).collect();
        ch[5][0] = 1.0; // LFE only
        assert!(s.process_surround(&mut ch, &mut layout));
        assert!(ch.iter().all(|c| c.iter().all(|v| v.abs() < 1e-9)), "LFE to Rev off: nothing");
        s.set(LFE_REV, 0.0);
        let mut ch: Vec<Vec<f32>> = (0..6).map(|_| vec![0.0; 4800]).collect();
        ch[5][0] = 1.0;
        s.process_surround(&mut ch, &mut layout);
        assert!(ch[0].iter().any(|v| v.abs() > 1e-5), "LFE feeds the reverb");
        assert!(ch[5].iter().all(|v| v.abs() < 1e-9), "no LFE in the reverb output");
        let mut ch: Vec<Vec<f32>> = (0..6).map(|_| vec![0.0; 4800]).collect();
        ch[1][0] = 1.0;
        s.process_surround(&mut ch, &mut layout);
        assert!(ch[1].iter().any(|v| v.abs() > 1e-5), "the centre has its own reverb");
        s.set(C_LEVEL, -96.0);
        let mut ch: Vec<Vec<f32>> = (0..6).map(|_| vec![0.0; 4800]).collect();
        ch[1][0] = 1.0;
        s.process_surround(&mut ch, &mut layout);
        assert!(ch[1].iter().all(|v| v.abs() < 1e-9), "C at the bottom silences the centre reverb");
    }
}
