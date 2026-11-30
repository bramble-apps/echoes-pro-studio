//! Delay Designer: Logic's multi-tap delay with up to 26 taps (A–Z), all fed from the input,
//! as the Effects guide describes it.
//!
//! - Each tap: delay time (up to 10 s), filter on / off with HP and LP cutoffs, a shared 6 or
//!   12 dB slope and resonance, pitch on / off with Transpose (semitones) and Fine (cents), Flip
//!   (swaps left and right), Pan (balance for stereo input), Spread, Mute and Level.
//! - Sync snaps every tap to the Grid (a note value) with Swing moving every second grid step
//!   (50 % straight); the taps keep their grid positions at a new tempo. Taps past 10 s are kept
//!   but don't play.
//! - Master: Feedback on / off, the feedback tap and its level, and the Dry / Wet mix.
//!
//! Tap A's delay, cutoffs and level, the grid, swing, sync, feedback and mix sit at the floats
//! the research decoded (21, 34, 35, 29, 0, 1, 10, 3, 4, 26, 28). Logic stores further taps as
//! variable-length records that aren't decoded, so taps B–Z and Tap A's other fields are our own
//! ids from 1000 (tap k at 1000 + 32 k, hidden: the window's Tap parameter bar edits them through
//! the "Selected Tap" controls at 1950).

use crate::kit::{Shifter, Svf, leak};
use crate::util::{Delay, Values, flush};
use lg_dsp::surround::{self as sur, Ch, Format, Pan};
use lg_dsp::{Effect, Param, Plugin, Unit};

pub const TAPS: usize = 26;
pub const GRID: u32 = 0;
pub const SWING: u32 = 1;
pub const FEEDBACK: u32 = 2;
/// Feedback Level in dB (as Logic stores it).
pub const FEEDBACK_LEVEL: u32 = 4;
pub const SYNC: u32 = 10;
pub const MIX_DRY: u32 = 26;
pub const MIX_WET: u32 = 28;
pub const FEEDBACK_TAP: u32 = 1900;
pub const SELECTED: u32 = 1901;
/// The MIDI controller (CC number, 0 = none) each Tap pad is assigned to: Start, Tap, Last Tap;
/// PAD_LEARN 1..3 makes the next controller received the one for that pad.
pub const PAD_START: u32 = 1910;
pub const PAD_TAP: u32 = 1911;
pub const PAD_LAST: u32 = 1912;
pub const PAD_LEARN: u32 = 1913;
/// The selected tap's fields (FIELDS order) at 1950 + field.
pub const SEL: u32 = 1950;

pub const FIELDS: &[(&str, f32, f32, f32, Unit)] = &[
    ("On", 0.0, 1.0, 0.0, Unit::OnOff),
    ("Delay", 1.0, 10000.0, 1000.0, Unit::Ms),
    ("Filter", 0.0, 1.0, 0.0, Unit::OnOff),
    ("HP Cutoff", 10.0, 20000.0, 19.711, Unit::Hz),
    ("LP Cutoff", 10.0, 20480.0, 20290.0, Unit::Hz),
    ("Slope 12 dB", 0.0, 1.0, 0.0, Unit::OnOff),
    ("Resonance", 0.0, 100.0, 0.0, Unit::Percent),
    ("Pitch", 0.0, 1.0, 0.0, Unit::OnOff),
    ("Transpose", -24.0, 24.0, 0.0, Unit::Semitones),
    ("Fine", -50.0, 50.0, 0.0, Unit::Cents),
    ("Flip", 0.0, 1.0, 0.0, Unit::OnOff),
    ("Pan", -100.0, 100.0, 0.0, Unit::Percent),
    ("Spread", 0.0, 100.0, 100.0, Unit::Percent),
    ("Mute", 0.0, 1.0, 0.0, Unit::OnOff),
    // (in dB, as Logic stores Tap A's)
    ("Level", -60.0, 12.0, 0.0, Unit::Db),
    // surround instances: where the tap's echo sits (the Pan field's stand-in) and how far it spreads
    ("Surround Angle", -180.0, 180.0, 0.0, Unit::None),
    ("Surround Diversity", 0.0, 100.0, 0.0, Unit::Percent),
];
pub const T_ON: usize = 0;
pub const T_DELAY: usize = 1;
pub const T_FILTER: usize = 2;
pub const T_HP: usize = 3;
pub const T_LP: usize = 4;
pub const T_SLOPE: usize = 5;
pub const T_RESO: usize = 6;
pub const T_PITCH: usize = 7;
pub const T_TRANSP: usize = 8;
pub const T_FINE: usize = 9;
pub const T_FLIP: usize = 10;
pub const T_PAN: usize = 11;
pub const T_SPREAD: usize = 12;
pub const T_MUTE: usize = 13;
pub const T_LEVEL: usize = 14;
pub const T_ANGLE: usize = 15;
pub const T_DIV: usize = 16;

/// A tap field's id: Tap A's decoded fields at Logic's floats (R9 map 2026-11-29: Level 23 dB,
/// Mute 24, Filter 36, Resonance 37, Slope 38, Transpose 39, Pitch 40), the rest ours.
pub const fn tap_id(k: usize, f: usize) -> u32 {
    if k == 0 {
        match f {
            T_DELAY => return 21,
            T_HP => return 34,
            T_LP => return 35,
            T_LEVEL => return 23,
            T_MUTE => return 24,
            T_FILTER => return 36,
            T_RESO => return 37,
            T_SLOPE => return 38,
            T_TRANSP => return 39,
            T_PITCH => return 40,
            _ => {}
        }
    }
    1000 + 32 * k as u32 + f as u32
}

pub fn tap_letter(k: usize) -> char {
    (b'A' + k.min(25) as u8) as char
}

const GRIDS: &[&str] = &["1/1", "1/2", "1/4", "1/8", "1/16", "1/32", "1/64", "1/4 T", "1/8 T", "1/16 T"];
/// Grid choices as a share of a whole note (the decoded float stores the share).
const GRID_SHARE: [f32; 10] = [1.0, 0.5, 0.25, 0.125, 0.0625, 0.03125, 0.015625, 1.0 / 6.0, 1.0 / 12.0, 1.0 / 24.0];

static PARAMS: std::sync::LazyLock<Vec<Param>> = std::sync::LazyLock::new(|| {
    let mut v = vec![
        Param::new(GRID, "Grid", 0.015625, 1.0, 0.0625, Unit::None),
        Param::new(SWING, "Swing", 0.0, 100.0, 50.0, Unit::Percent),
        Param::new(FEEDBACK, "Feedback", 0.0, 1.0, 0.0, Unit::OnOff),
        Param::new(FEEDBACK_LEVEL, "Feedback Level", -96.0, 0.0, -6.0, Unit::Db),
        Param::new(SYNC, "Sync", 0.0, 1.0, 1.0, Unit::OnOff),
        Param::new(MIX_DRY, "Mix Original", 0.0, 100.0, 100.0, Unit::Percent),
        Param::new(MIX_WET, "Mix Effect", 0.0, 100.0, 90.0, Unit::Percent),
        Param::menu(FEEDBACK_TAP, "Feedback Tap", &["A", "B", "C", "D", "E", "F", "G", "H", "I", "J", "K", "L", "M", "N", "O", "P", "Q", "R", "S", "T", "U", "V", "W", "X", "Y", "Z"], 0.0),
        Param::new(PAD_START, "Start Pad CC", 0.0, 127.0, 0.0, Unit::None).hide(),
        Param::new(PAD_TAP, "Tap Pad CC", 0.0, 127.0, 0.0, Unit::None).hide(),
        Param::new(PAD_LAST, "Last Tap Pad CC", 0.0, 127.0, 0.0, Unit::None).hide(),
        Param::new(PAD_LEARN, "Pad Learn", 0.0, 3.0, 0.0, Unit::None).hide(),
        Param::menu(SELECTED, "Selected Tap", &["A", "B", "C", "D", "E", "F", "G", "H", "I", "J", "K", "L", "M", "N", "O", "P", "Q", "R", "S", "T", "U", "V", "W", "X", "Y", "Z"], 0.0),
    ];
    for (f, (n, lo, hi, d, u)) in FIELDS.iter().enumerate() {
        if f == T_ON {
            continue;
        }
        let mut p = Param::new(SEL + f as u32, leak(format!("Tap {n}")), *lo, *hi, *d, *u);
        p.choices = &[];
        v.push(p);
    }
    for k in 0..TAPS {
        for (f, (n, lo, hi, d, u)) in FIELDS.iter().enumerate() {
            let d = if f == T_ON && k == 0 { 1.0 } else { *d };
            let p = Param::new(tap_id(k, f), leak(format!("Tap {} {n}", tap_letter(k))), *lo, *hi, d, *u);
            // Tap A's decoded fields stay visible (as before); everything else is the window's
            v.push(if k == 0 && matches!(f, T_DELAY | T_HP | T_LP | T_LEVEL) { p } else { p.hide() });
        }
    }
    v
});

struct TapState {
    hp: [Svf; 2],
    lp: [Svf; 2],
    hp1: [f32; 2],
    lp1: [f32; 2],
    shift: [Shifter; 2],
}

/// One channel of a tap's filter (high-pass `hp`, low-pass `lp`, 12 dB steep or 6 dB), the two
/// in parallel as a band reject when the high-pass sits above the low-pass.
fn filter_one(t: &mut TapState, s: usize, y: f32, steep: bool, hp: f32, lp: f32, rate: f32) -> f32 {
    if hp > lp {
        if steep {
            return t.hp[s].run(y).high + t.lp[s].run(y).low;
        }
        let a_hp = 1.0 - (-std::f32::consts::TAU * hp.min(rate * 0.45) / rate).exp();
        let a_lp = 1.0 - (-std::f32::consts::TAU * lp.min(rate * 0.45) / rate).exp();
        t.hp1[s] = flush(t.hp1[s] + a_hp * (y - t.hp1[s]));
        t.lp1[s] = flush(t.lp1[s] + a_lp * (y - t.lp1[s]));
        return (y - t.hp1[s]) + t.lp1[s];
    }
    if steep {
        let mut y = y;
        if hp > 20.0 {
            y = t.hp[s].run(y).high;
        }
        if lp < 20000.0 {
            y = t.lp[s].run(y).low;
        }
        return y;
    }
    let a_hp = 1.0 - (-std::f32::consts::TAU * hp / rate).exp();
    let a_lp = 1.0 - (-std::f32::consts::TAU * lp.min(rate * 0.45) / rate).exp();
    t.hp1[s] = flush(t.hp1[s] + a_hp * (y - t.hp1[s]));
    let h = y - t.hp1[s];
    t.lp1[s] = flush(t.lp1[s] + a_lp * (h - t.lp1[s]));
    t.lp1[s]
}

pub struct DelayDesigner {
    p: Values,
    rate: f32,
    bpm: f64,
    line: [Delay; 2],
    taps: Vec<TapState>,
    fb: [f32; 2],
    /// Per tap (computed on change): delay samples, playing, gains (LL, RL, LR, RR), pitch ratio.
    plan: Vec<(f32, bool, [f32; 4], f32)>,
    /// Surround instances: one delay line per input channel (each channel is processed on its
    /// own), built on the first surround block.
    sur: Option<Box<SurState>>,
    /// Tap recording from the MIDI-assigned pads: (samples since Start, tap times in ms so far).
    rec: Option<(usize, Vec<f32>)>,
    /// Counts parameter changes (the surround gains are rebuilt when it moves).
    epoch: u64,
}

struct SurState {
    layout: Vec<Ch>,
    line: Vec<Delay>,
    /// [channel][tap].
    taps: Vec<Vec<TapState>>,
    fb: Vec<f32>,
    /// [tap][input channel] -> gain per output channel (layout order).
    gains: Vec<Vec<Vec<f32>>>,
    seen: u64,
}

impl DelayDesigner {
    pub fn new(rate: f32) -> DelayDesigner {
        let mut d = DelayDesigner {
            p: Values::new(PARAMS.as_slice()),
            rate,
            bpm: 120.0,
            line: [Delay::new((10.1 * rate) as usize), Delay::new((10.1 * rate) as usize)],
            taps: (0..TAPS).map(|_| TapState { hp: [Svf::default(); 2], lp: [Svf::default(); 2], hp1: [0.0; 2], lp1: [0.0; 2], shift: [Shifter::new(rate, 30.0), Shifter::new(rate, 30.0)] }).collect(),
            fb: [0.0; 2],
            plan: vec![(1.0, false, [0.0; 4], 1.0); TAPS],
            sur: None,
            rec: None,
            epoch: 1,
        };
        d.update();
        d
    }

    pub fn tap(&self, k: usize, f: usize) -> f32 {
        self.p.get(tap_id(k, f))
    }

    /// The taps that exist, by delay time: (tap index, delay ms as played).
    pub fn taps_in_time(&self) -> Vec<(usize, f32)> {
        let mut v: Vec<(usize, f32)> = (0..TAPS).filter(|k| self.tap(*k, T_ON) >= 0.5).map(|k| (k, self.played_ms(k))).collect();
        v.sort_by(|a, b| a.1.partial_cmp(&b.1).unwrap());
        v
    }

    /// The feedback gain: Feedback Level 0 % is none, 100 % feeds the tap back at full volume.
    pub fn fb_gain(&self) -> f32 {
        if self.p.get(FEEDBACK_LEVEL) <= -95.9 { 0.0 } else { lg_dsp::db_to_gain(self.p.get(FEEDBACK_LEVEL)).clamp(0.0, 1.0) }
    }

    /// The grid step in ms at the tempo.
    pub fn grid_ms(&self) -> f32 {
        self.p.get(GRID) * 4.0 * 60000.0 / self.bpm as f32
    }

    /// A delay snapped to the grid with swing (every second step moved), as Sync plays it.
    pub fn snap_ms(&self, ms: f32) -> f32 {
        if !self.p.on(SYNC) {
            return ms;
        }
        snap_to_grid(ms, self.grid_ms(), self.p.get(SWING))
    }

    fn played_ms(&self, k: usize) -> f32 {
        self.snap_ms(self.tap(k, T_DELAY))
    }

    /// Adds a tap at a delay time (the first free letter); its index.
    pub fn add_tap(&mut self, ms: f32) -> Option<usize> {
        let k = (0..TAPS).find(|k| self.tap(*k, T_ON) < 0.5)?;
        for (f, (_, _, _, d, _)) in FIELDS.iter().enumerate() {
            self.p.set(tap_id(k, f), *d);
        }
        self.p.set(tap_id(k, T_ON), 1.0);
        self.p.set(tap_id(k, T_DELAY), ms);
        self.update();
        Some(k)
    }

    pub fn delete_tap(&mut self, k: usize) {
        if self.taps_in_time().len() > 1 {
            self.p.set(tap_id(k, T_ON), 0.0);
            self.update();
        }
    }

    /// Replaces every tap with taps at these times (the Tap pads: Start, Tap…, Last Tap); the
    /// last becomes the feedback tap.
    pub fn set_taps(&mut self, times_ms: &[f32]) {
        for k in 0..TAPS {
            self.p.set(tap_id(k, T_ON), 0.0);
        }
        let mut last = 0;
        for t in times_ms.iter().take(TAPS) {
            if let Some(k) = self.add_tap(*t) {
                last = k;
            }
        }
        self.p.set(FEEDBACK_TAP, last as f32);
        self.update();
    }

    fn update(&mut self) {
        let rate = self.rate;
        self.epoch += 1;
        let stereo_pan = |pan: f32, spread: f32, flip: bool| {
            // balance and spread: spread 100 % keeps L and R apart, 0 % folds them to the pan
            let pan = if flip { -pan } else { pan } / 100.0;
            let s = spread / 100.0;
            let (ll, rr) = (0.5 + 0.5 * s, 0.5 + 0.5 * s);
            let (rl, lr) = (0.5 - 0.5 * s, 0.5 - 0.5 * s);
            // pan: +100 % is full left (as the guide's field counts)
            let gl = (1.0 + pan).min(1.0);
            let gr = (1.0 - pan).min(1.0);
            let m = if flip { [lr * gl, rr * gl, ll * gr, rl * gr] } else { [ll * gl, rl * gl, lr * gr, rr * gr] };
            m
        };
        for k in 0..TAPS {
            let on = self.tap(k, T_ON) >= 0.5 && self.tap(k, T_MUTE) < 0.5;
            let ms = self.played_ms(k);
            let samples = ms * 0.001 * rate;
            let plays = on && ms <= 10000.0;
            let lvl = lg_dsp::db_to_gain(self.tap(k, T_LEVEL));
            let g = stereo_pan(self.tap(k, T_PAN), self.tap(k, T_SPREAD), self.tap(k, T_FLIP) >= 0.5).map(|x| x * lvl);
            let ratio = if self.tap(k, T_PITCH) >= 0.5 { 2f32.powf((self.tap(k, T_TRANSP) + self.tap(k, T_FINE) / 100.0) / 12.0) } else { 1.0 };
            self.plan[k] = (samples.clamp(1.0, 10.0 * rate), plays, g, ratio);
            let q = 0.5 + 0.08 * self.tap(k, T_RESO);
            let (hp, lp) = (self.tap(k, T_HP), self.tap(k, T_LP));
            let t = &mut self.taps[k];
            for s in 0..2 {
                t.hp[s].set(rate, hp, q);
                t.lp[s].set(rate, lp.min(rate * 0.45), q);
            }
        }
    }

    fn clear(&mut self) {
        self.line[0].clear();
        self.line[1].clear();
        self.fb = [0.0; 2];
        for t in self.taps.iter_mut() {
            for s in 0..2 {
                t.hp[s].clear();
                t.lp[s].clear();
                t.shift[s].clear();
            }
            t.hp1 = [0.0; 2];
            t.lp1 = [0.0; 2];
        }
    }
}

impl Effect for DelayDesigner {
    fn process(&mut self, left: &mut [f32], right: &mut [f32]) {
        let rate = self.rate;
        if let Some(r) = self.rec.as_mut() {
            r.0 += left.len();
        }
        let fb_on = self.p.on(FEEDBACK);
        let fb_g = if fb_on { self.fb_gain() } else { 0.0 };
        let fb_tap = self.p.idx(FEEDBACK_TAP);
        let (dry, wet) = (self.p.get(MIX_DRY) / 100.0, self.p.get(MIX_WET) / 100.0);
        let filt: Vec<(bool, bool, f32, f32)> = (0..TAPS).map(|k| (self.tap(k, T_FILTER) >= 0.5, self.tap(k, T_SLOPE) >= 0.5, self.tap(k, T_HP), self.tap(k, T_LP))).collect();
        for i in 0..left.len().min(right.len()) {
            let (xl, xr) = (left[i], right[i]);
            let (mut wl, mut wr) = (0.0, 0.0);
            let mut fbs = [0f32; 2];
            for k in 0..TAPS {
                let (d, plays, g, ratio) = self.plan[k];
                if !plays {
                    continue;
                }
                let t = &mut self.taps[k];
                let mut y = [self.line[0].read(d), self.line[1].read(d)];
                let (fon, steep, hp, lp) = filt[k];
                if fon {
                    for s in 0..2 {
                        y[s] = filter_one(t, s, y[s], steep, hp, lp, rate);
                    }
                }
                if ratio != 1.0 {
                    y[0] = t.shift[0].run(y[0], ratio);
                    y[1] = t.shift[1].run(y[1], ratio);
                }
                let ol = y[0] * g[0] + y[1] * g[1];
                let or = y[0] * g[2] + y[1] * g[3];
                if k == fb_tap {
                    fbs = [ol, or];
                }
                wl += ol;
                wr += or;
            }
            self.fb = [flush(fbs[0] * fb_g), flush(fbs[1] * fb_g)];
            self.line[0].push(xl + self.fb[0]);
            self.line[1].push(xr + self.fb[1]);
            left[i] = xl * dry + wl * wet;
            right[i] = xr * dry + wr * wet;
        }
    }
    fn set_tempo(&mut self, bpm: f64) {
        self.bpm = bpm.max(1.0);
        self.update();
    }
    /// The Tap pads on a MIDI controller: with a controller number assigned to Start, Tap and Last
    /// Tap (or learned), pressing (value 64 or more) does what the on-screen pad does.
    fn midi_cc(&mut self, cc: u8, value: u8) {
        let learn = self.p.get(PAD_LEARN).round() as u32;
        if (1..=3).contains(&learn) {
            if value >= 64 {
                self.p.set(PAD_START + learn - 1, cc as f32);
                self.p.set(PAD_LEARN, 0.0);
            }
            return;
        }
        if value < 64 {
            return;
        }
        let pad = |id: u32| {
            let n = self.p.get(id).round() as u8;
            n != 0 && n == cc
        };
        let now_ms = |s: &Self, r: &(usize, Vec<f32>)| r.0 as f32 / s.rate * 1000.0;
        if pad(PAD_START) {
            // Start erases the taps and starts the recording
            self.p.set(FEEDBACK, 0.0);
            self.rec = Some((0, Vec::new()));
        } else if pad(PAD_TAP) {
            if let Some(r) = self.rec.as_ref() {
                let t = now_ms(self, r);
                if r.1.len() < TAPS - 1 {
                    self.rec.as_mut().unwrap().1.push(t);
                }
            }
        } else if pad(PAD_LAST)
            && let Some(r) = self.rec.take()
        {
            let mut times = r.1.clone();
            times.push(r.0 as f32 / self.rate * 1000.0);
            times.retain(|t| *t >= 1.0);
            if !times.is_empty() {
                self.set_taps(&times);
                self.p.set(FEEDBACK, 1.0);
            }
        }
    }

    fn process_surround(&mut self, chans: &mut Vec<Vec<f32>>, layout: &mut Vec<Ch>) -> bool {
        let Some(fmt) = Format::of_channels(layout) else { return false };
        if let Some(r) = self.rec.as_mut() {
            r.0 += chans.first().map_or(0, |c| c.len());
        }
        let n = layout.len().min(chans.len());
        let len = chans.iter().map(|c| c.len()).min().unwrap_or(0);
        let rate = self.rate;
        let mut st = match self.sur.take() {
            Some(st) if st.layout == *layout => st,
            _ => Box::new(SurState {
                layout: layout.clone(),
                line: (0..n).map(|_| Delay::new((10.1 * rate) as usize)).collect(),
                taps: (0..n).map(|_| (0..TAPS).map(|_| TapState { hp: [Svf::default(); 2], lp: [Svf::default(); 2], hp1: [0.0; 2], lp1: [0.0; 2], shift: [Shifter::new(rate, 30.0), Shifter::new(rate, 1.0)] }).collect()).collect(),
                fb: vec![0.0; n],
                gains: Vec::new(),
                seen: 0,
            }),
        };
        if st.seen != self.epoch || st.gains.is_empty() {
            st.seen = self.epoch;
            st.gains = (0..TAPS).map(|k| (0..n).map(|c| self.surround_gains(fmt, layout, c, k)).collect()).collect();
            for k in 0..TAPS {
                let q = 0.5 + 0.08 * self.tap(k, T_RESO);
                let (hp, lp) = (self.tap(k, T_HP), self.tap(k, T_LP));
                for c in 0..n {
                    st.taps[c][k].hp[0].set(rate, hp, q);
                    st.taps[c][k].lp[0].set(rate, lp.min(rate * 0.45), q);
                }
            }
        }
        let fb_g = if self.p.on(FEEDBACK) { self.fb_gain() } else { 0.0 };
        let fb_tap = self.p.idx(FEEDBACK_TAP);
        let (dry, wet) = (self.p.get(MIX_DRY) / 100.0, self.p.get(MIX_WET) / 100.0);
        let live: Vec<usize> = (0..TAPS).filter(|k| self.plan[*k].1).collect();
        let filt: Vec<(bool, bool, f32, f32)> = (0..TAPS).map(|k| (self.tap(k, T_FILTER) >= 0.5, self.tap(k, T_SLOPE) >= 0.5, self.tap(k, T_HP), self.tap(k, T_LP))).collect();
        let mut acc = vec![0f32; n];
        let mut fbs = vec![0f32; n];
        let mut inp = vec![0f32; n];
        for i in 0..len {
            acc.iter_mut().for_each(|a| *a = 0.0);
            fbs.iter_mut().for_each(|a| *a = 0.0);
            for c in 0..n {
                inp[c] = chans[c][i];
            }
            for &k in &live {
                let (d, _, _, ratio) = self.plan[k];
                let (fon, steep, hp, lp) = filt[k];
                for c in 0..n {
                    let mut y = st.line[c].read(d);
                    let t = &mut st.taps[c][k];
                    if fon {
                        y = filter_one(t, 0, y, steep, hp, lp, rate);
                    }
                    if ratio != 1.0 {
                        y = t.shift[0].run(y, ratio);
                    }
                    for (o, g) in st.gains[k][c].iter().enumerate() {
                        acc[o] += y * g;
                        if k == fb_tap {
                            fbs[o] += y * g;
                        }
                    }
                }
            }
            for c in 0..n {
                st.fb[c] = flush(fbs[c] * fb_g);
                st.line[c].push(inp[c] + st.fb[c]);
                chans[c][i] = inp[c] * dry + acc[c] * wet;
            }
        }
        self.sur = Some(st);
        true
    }
}

impl DelayDesigner {
    /// Surround: where input channel `c`'s echo from tap `k` lands: the tap's angle turns the
    /// channel's own position round the room, its diversity spreads it over more speakers
    /// (the LFE stays on the LFE). Gains per output channel, the tap's level included.
    fn surround_gains(&self, fmt: Format, layout: &[Ch], c: usize, k: usize) -> Vec<f32> {
        let mut out = vec![0f32; layout.len()];
        let lvl = lg_dsp::db_to_gain(self.tap(k, T_LEVEL));
        if layout[c] == Ch::Lfe {
            out[c] = lvl;
            return out;
        }
        let pan = Pan { angle: sur::position(fmt, layout[c]).0 + self.tap(k, T_ANGLE), diversity: (self.tap(k, T_DIV) / 100.0).clamp(0.0, 1.0), ..Pan::default() };
        let g = sur::mono_gains(fmt, &pan);
        for (o, ch) in layout.iter().enumerate() {
            if let Some(i) = fmt.index(*ch) {
                out[o] = g[i] * lvl;
            }
        }
        out
    }
}

impl Plugin for DelayDesigner {
    fn params(&self) -> &[Param] {
        self.p.defs
    }
    fn get(&self, id: u32) -> f32 {
        if (SEL..SEL + FIELDS.len() as u32).contains(&id) {
            return self.tap(self.p.idx(SELECTED), (id - SEL) as usize);
        }
        self.p.shown(id)
    }
    fn set(&mut self, id: u32, value: f32) {
        if (SEL..SEL + FIELDS.len() as u32).contains(&id) {
            let k = self.p.idx(SELECTED);
            let f = (id - SEL) as usize;
            self.p.set(tap_id(k, f), value);
            // editing a filter or pitch value turns that module on (the first time)
            if matches!(f, T_HP | T_LP | T_RESO) {
                self.p.set(tap_id(k, T_FILTER), 1.0);
            }
            if matches!(f, T_TRANSP | T_FINE) {
                self.p.set(tap_id(k, T_PITCH), 1.0);
            }
            self.update();
            return;
        }
        if id == GRID {
            // the grid menu's shares (any stored value snaps to the nearest)
            let v = GRID_SHARE.iter().copied().min_by(|a, b| (a - value).abs().partial_cmp(&(b - value).abs()).unwrap()).unwrap_or(value);
            self.p.set(id, v);
            self.update();
            return;
        }
        let was_sync = self.p.on(SYNC);
        if self.p.set(id, value) {
            if id == SYNC && !was_sync && self.p.on(SYNC) {
                // Sync on: every tap moves to the nearest grid delay time
                for k in 0..TAPS {
                    if self.tap(k, T_ON) >= 0.5 {
                        let t = self.snap_ms(self.tap(k, T_DELAY)).clamp(1.0, 10000.0);
                        self.p.set(tap_id(k, T_DELAY), t);
                    }
                }
            }
            self.update();
        }
    }
    fn reset(&mut self) {
        self.clear();
    }
    fn tail(&self) -> f32 {
        let last = self.taps_in_time().last().map_or(1000.0, |t| t.1) / 1000.0;
        if self.p.on(FEEDBACK) { (last * (1.0 + 60.0 / (-lg_dsp::gain_to_db(self.fb_gain())).max(0.5))).min(60.0) } else { last + 0.1 }
    }
    fn load_floats(&mut self, floats: &[f32]) {
        for d in self.p.defs {
            if let Some(v) = floats.get(d.id as usize) {
                self.p.load(d.id, *v);
            }
        }
        // Tap A always exists (a project's block has no on switch for it)
        if floats.len() < 1000 {
            self.p.set(tap_id(0, T_ON), 1.0);
        }
        self.update();
    }
}

/// A delay time snapped to a grid of `grid_ms` steps with swing (percent; every second step
/// moved, 50 = straight): what Sync plays, and where a tap created or moved in sync mode lands.
pub fn snap_to_grid(ms: f32, grid_ms: f32, swing_pct: f32) -> f32 {
    let g = grid_ms.max(0.01);
    let swing = (swing_pct / 100.0).clamp(0.0, 1.0);
    // pairs of grid steps: the second step sits at swing × 2 steps into the pair
    let pair = 2.0 * g;
    let n = (ms / pair).floor();
    let within = ms - n * pair;
    let cands = [0.0, swing * pair, pair];
    let best = cands.iter().copied().min_by(|a, b| (a - within).abs().partial_cmp(&(b - within).abs()).unwrap()).unwrap();
    (n * pair + best).max(g.min(ms.max(1.0)))
}

/// The grid positions (ms) inside `0..=to_ms`, swing applied: where the Identification bar draws
/// its grid in sync mode.
pub fn grid_lines(grid_ms: f32, swing_pct: f32, to_ms: f32) -> Vec<f32> {
    let g = grid_ms.max(0.5);
    let swing = (swing_pct / 100.0).clamp(0.0, 1.0);
    let mut v = Vec::new();
    let mut k = 0usize;
    loop {
        let t = if k % 2 == 1 { (k - 1) as f32 * g + swing * 2.0 * g } else { k as f32 * g };
        if t > to_ms || v.len() > 4000 {
            break;
        }
        if t > 0.0 {
            v.push(t);
        }
        k += 1;
    }
    v
}

pub fn grid_names() -> &'static [&'static str] {
    GRIDS
}
pub fn grid_share(i: usize) -> f32 {
    GRID_SHARE[i.min(GRID_SHARE.len() - 1)]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn impulse(dd: &mut DelayDesigner, n: usize) -> (Vec<f32>, Vec<f32>) {
        let mut l = vec![0.0; n];
        l[0] = 1.0;
        let mut r = l.clone();
        dd.process(&mut l, &mut r);
        (l, r)
    }

    #[test]
    fn default_tap_a_at_one_second() {
        let mut dd = DelayDesigner::new(48000.0);
        dd.set(SYNC, 0.0);
        let (l, _) = impulse(&mut dd, 50000);
        let at = (100..50000).max_by(|a, b| l[*a].abs().partial_cmp(&l[*b].abs()).unwrap()).unwrap();
        assert!((at as i64 - 48000).abs() <= 1, "{at}");
        // (Tap A at 0 dB, Logic's default, through the 90 % effect mix)
        assert!((l[at] - 0.9).abs() < 0.02, "{}", l[at]);
    }

    #[test]
    fn three_taps_sync_and_swing() {
        let mut dd = DelayDesigner::new(48000.0);
        dd.set_tempo(120.0);
        // 1/16 at 120 = 125 ms; 380 ms snaps to 375
        dd.set(SELECTED, 0.0);
        dd.set(SEL + T_DELAY as u32, 380.0);
        assert!((dd.played_ms(0) - 375.0).abs() < 0.01);
        let b = dd.add_tap(130.0).unwrap();
        assert_eq!(tap_letter(b), 'B');
        assert!((dd.played_ms(b) - 125.0).abs() < 0.01);
        // swing 75 %: the second step of each pair moves later (125 → 187.5)
        dd.set(SWING, 75.0);
        assert!((dd.played_ms(b) - 187.5).abs() < 0.01, "{}", dd.played_ms(b));
        let (l, _) = impulse(&mut dd, 24000);
        let peaks: Vec<usize> = (1..24000).filter(|i| l[*i].abs() > 0.3).collect();
        assert!(peaks.contains(&9000) && peaks.contains(&21000), "{peaks:?}");
    }

    #[test]
    fn pan_and_flip() {
        let mut dd = DelayDesigner::new(48000.0);
        dd.set(SYNC, 0.0);
        dd.set(SEL + T_DELAY as u32, 10.0);
        dd.set(SEL + T_PAN as u32, 100.0); // full left
        dd.set(SEL + T_SPREAD as u32, 0.0);
        let mut l = vec![0.0; 1000];
        let mut r = vec![0.0; 1000];
        l[0] = 1.0;
        r[0] = 1.0;
        dd.process(&mut l, &mut r);
        assert!(l[480].abs() > 0.5 && r[480].abs() < 1e-6, "{} {}", l[480], r[480]);
        dd.reset();
        dd.set(SEL + T_FLIP as u32, 1.0);
        let mut l = vec![0.0; 1000];
        let mut r = vec![0.0; 1000];
        l[0] = 1.0;
        r[0] = 1.0;
        dd.process(&mut l, &mut r);
        assert!(r[480].abs() > 0.5 && l[480].abs() < 1e-6);
    }

    #[test]
    fn feedback_tap_repeats() {
        let mut dd = DelayDesigner::new(48000.0);
        dd.set(SYNC, 0.0);
        dd.set(SEL + T_DELAY as u32, 100.0);
        dd.set(FEEDBACK, 1.0);
        dd.set(FEEDBACK_LEVEL, -6.0206);
        let (l, _) = impulse(&mut dd, 20000);
        assert!(l[4800].abs() > 0.5 && l[9600].abs() > 0.15 && l[9600].abs() < l[4800].abs());
    }

    #[test]
    fn tap_filter_and_pitch() {
        let mut dd = DelayDesigner::new(48000.0);
        dd.set(SYNC, 0.0);
        dd.set(MIX_DRY, 0.0);
        dd.set(SEL + T_DELAY as u32, 5.0);
        dd.set(SEL + T_SLOPE as u32, 1.0);
        dd.set(SEL + T_LP as u32, 500.0);
        let mut l: Vec<f32> = (0..48000).map(|i| (std::f32::consts::TAU * 6000.0 * i as f32 / 48000.0).sin()).collect();
        let mut r = l.clone();
        dd.process(&mut l, &mut r);
        let p = l[24000..].iter().fold(0.0f32, |m, v| m.max(v.abs()));
        assert!(p < 0.02, "{p}");
        let mut dd = DelayDesigner::new(48000.0);
        dd.set(SYNC, 0.0);
        dd.set(MIX_DRY, 0.0);
        dd.set(SEL + T_DELAY as u32, 5.0);
        dd.set(SEL + T_TRANSP as u32, 12.0);
        let mut l: Vec<f32> = (0..24000).map(|i| (std::f32::consts::TAU * 200.0 * i as f32 / 48000.0).sin()).collect();
        let mut r = l.clone();
        dd.process(&mut l, &mut r);
        let f = crate::kit::yin(&l[12000..16096], 48000.0, 50.0, 2000.0).unwrap();
        assert!((f - 400.0).abs() < 10.0, "{f}");
    }

    #[test]
    fn tap_pads_replace_taps() {
        let mut dd = DelayDesigner::new(48000.0);
        dd.set_taps(&[200.0, 400.0, 650.0]);
        assert_eq!(dd.taps_in_time().len(), 3);
        assert_eq!(dd.p.idx(FEEDBACK_TAP), 2);
    }

    /// High-pass above low-pass: a band reject (a tone between them is cut, the outsides pass).
    #[test]
    fn crossed_filters_reject_a_band() {
        let mut dd = DelayDesigner::new(48000.0);
        dd.set(SEL + T_FILTER as u32, 1.0);
        dd.set(SEL + T_HP as u32, 4000.0);
        dd.set(SEL + T_LP as u32, 300.0);
        dd.set(MIX_DRY, 0.0);
        let tone = |f: f32| -> f32 {
            let mut d = DelayDesigner::new(48000.0);
            for (id, v) in [(SEL + T_FILTER as u32, 1.0), (SEL + T_HP as u32, 4000.0), (SEL + T_LP as u32, 300.0), (MIX_DRY, 0.0), (SEL + T_DELAY as u32, 10.0), (SEL + T_ON as u32, 1.0)] {
                d.set(id, v);
            }
            let mut l: Vec<f32> = (0..48000).map(|i| (std::f32::consts::TAU * f * i as f32 / 48000.0).sin()).collect();
            let mut r = l.clone();
            d.process(&mut l, &mut r);
            l[24000..].iter().map(|x| x * x).sum::<f32>()
        };
        let (low, mid, high) = (tone(80.0), tone(1100.0), tone(12000.0));
        assert!(mid < low * 0.3 && mid < high * 0.3, "{low} {mid} {high}");
    }

    #[test]
    fn feedback_level_is_in_db() {
        let run = |pct: f32| {
            let mut dd = DelayDesigner::new(48000.0);
            dd.set(SYNC, 0.0);
            dd.set(SEL + T_DELAY as u32, 100.0);
            dd.set(SEL + T_LEVEL as u32, 0.0);
            dd.set(FEEDBACK, 1.0);
            dd.set(FEEDBACK_LEVEL, pct);
            impulse(&mut dd, 20000).0
        };
        assert!(run(-96.0)[9600].abs() < 1e-6, "-96 dB is no feedback");
        let full = run(0.0);
        assert!((full[9600].abs() - full[4800].abs()).abs() < 0.01, "0 dB repeats at full volume");
        // a project's -6 dB reads back as it was saved
        let mut dd = DelayDesigner::new(48000.0);
        let mut f = vec![0.0; 40];
        f[FEEDBACK_LEVEL as usize] = -6.0;
        dd.load_floats(&f);
        assert_eq!(dd.get(FEEDBACK_LEVEL), -6.0);
    }

    #[test]
    fn sync_on_moves_taps_to_the_grid() {
        let mut dd = DelayDesigner::new(48000.0);
        dd.set_tempo(120.0);
        dd.set(SYNC, 0.0);
        dd.set(SEL + T_DELAY as u32, 380.0);
        let b = dd.add_tap(130.0).unwrap();
        assert_eq!(dd.tap(b, T_DELAY), 130.0);
        dd.set(SYNC, 1.0);
        assert!((dd.tap(0, T_DELAY) - 375.0).abs() < 0.01 && (dd.tap(b, T_DELAY) - 125.0).abs() < 0.01);
    }

    #[test]
    fn grid_snap_and_lines() {
        assert!((snap_to_grid(380.0, 125.0, 50.0) - 375.0).abs() < 0.01);
        assert!((snap_to_grid(190.0, 125.0, 75.0) - 187.5).abs() < 0.01);
        let l = grid_lines(125.0, 50.0, 500.0);
        assert_eq!(l, vec![125.0, 250.0, 375.0, 500.0]);
        assert_eq!(grid_lines(125.0, 75.0, 300.0), vec![187.5, 250.0]);
    }

    fn surround_impulse(dd: &mut DelayDesigner, into: usize, n: usize, len: usize) -> Vec<Vec<f32>> {
        let mut chans = vec![vec![0.0; len]; n];
        chans[into][0] = 1.0;
        let mut lay = vec![Ch::L, Ch::R, Ch::C, Ch::Lfe, Ch::Ls, Ch::Rs];
        assert!(dd.process_surround(&mut chans, &mut lay));
        chans
    }

    #[test]
    fn surround_channels_are_processed_independently() {
        let mut dd = DelayDesigner::new(48000.0);
        dd.set(SYNC, 0.0);
        dd.set(MIX_DRY, 0.0);
        dd.set(SEL + T_DELAY as u32, 10.0);
        // an impulse in C only: the echo stays at the front centre; nothing in the others
        let c = surround_impulse(&mut dd, 2, 6, 1000);
        assert!(c[2][480].abs() > 0.4, "{}", c[2][480]);
        for o in [0, 1, 3, 4, 5] {
            assert!(c[o].iter().all(|x| x.abs() < 1e-5), "channel {o}");
        }
    }

    #[test]
    fn surround_angle_and_diversity_place_the_echo() {
        let mut dd = DelayDesigner::new(48000.0);
        dd.set(SYNC, 0.0);
        dd.set(MIX_DRY, 0.0);
        dd.set(SEL + T_DELAY as u32, 10.0);
        // turn the centre channel's echo 110 degrees to the right: it lands on the right surround
        dd.set(SEL + T_ANGLE as u32, 110.0);
        let c = surround_impulse(&mut dd, 2, 6, 1000);
        assert!(c[5][480].abs() > 0.4 && c[2][480].abs() < 0.05 && c[0][480].abs() < 1e-3, "{:?}", c.iter().map(|x| x[480]).collect::<Vec<_>>());
        // full diversity spreads it over every speaker (not the LFE)
        dd.set(SEL + T_DIV as u32, 100.0);
        let c = surround_impulse(&mut dd, 2, 6, 1000);
        assert!([0, 1, 2, 4, 5].iter().all(|o| c[*o][480].abs() > 0.1) && c[3][480].abs() < 1e-6);
    }

    #[test]
    fn midi_pads_record_taps() {
        let mut dd = DelayDesigner::new(48000.0);
        dd.set(SYNC, 0.0);
        for (id, cc) in [(PAD_START, 20.0), (PAD_TAP, 21.0), (PAD_LAST, 22.0)] {
            dd.set(id, cc);
        }
        let mut block = |dd: &mut DelayDesigner, n: usize| dd.process(&mut vec![0.0; n], &mut vec![0.0; n]);
        dd.midi_cc(20, 127);
        block(&mut dd, 24000);
        dd.midi_cc(21, 127);
        block(&mut dd, 24000);
        dd.midi_cc(21, 127);
        // releasing a button does nothing
        dd.midi_cc(21, 0);
        block(&mut dd, 24000);
        dd.midi_cc(22, 127);
        let t: Vec<f32> = dd.taps_in_time().iter().map(|x| x.1).collect();
        assert_eq!(t.len(), 3, "{t:?}");
        assert!((t[0] - 500.0).abs() < 1.0 && (t[1] - 1000.0).abs() < 1.0 && (t[2] - 1500.0).abs() < 1.0, "{t:?}");
        assert!(dd.get(FEEDBACK) >= 0.5);
    }

    #[test]
    fn a_pad_learns_the_next_controller() {
        let mut dd = DelayDesigner::new(48000.0);
        dd.set(PAD_LEARN, 2.0);
        dd.midi_cc(55, 127);
        assert_eq!(dd.get(PAD_TAP), 55.0);
        assert_eq!(dd.get(PAD_LEARN), 0.0);
    }
}
