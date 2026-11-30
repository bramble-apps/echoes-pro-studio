//! Alchemy's per-source master voice section: the All / A–D buttons. With All, the global Num,
//! Trigger Mode, Glide Mode and Glide govern every source; a source button edits that source's
//! own values, which govern it (its `on` flag) until All overrides them again.
//! A child module of alchemy.rs (it works on the instrument's private state).

use super::*;
use lg_dsp::{Param, Unit};

/// Which voice-section button is shown (0 All, 1–4 A–D).
pub const SEL: u32 = 72000;
/// The per-source values: Num, Trigger Mode, Glide Mode, Glide, and "own values apply".
pub const NUM: u32 = 72010;
pub const TRIG: u32 = 72014;
pub const GMODE: u32 = 72018;
pub const GLIDE: u32 = 72022;
pub const OWN: u32 = 72030;

/// The id of a voice-section value for the button `sel` (0 All: the global one).
pub fn pid(sel: usize, global: u32) -> u32 {
    let base = match global {
        376 => NUM,
        371 => TRIG,
        98 => GLIDE,
        x if x == VOICE + 1 => GMODE,
        _ => return global,
    };
    if sel == 0 { global } else { base + sel as u32 - 1 }
}

pub fn params() -> Vec<Param> {
    let leak = |x: String| -> &'static str { Box::leak(x.into_boxed_str()) };
    let mut v = vec![Param::new(SEL, "Voice Source", 0.0, 4.0, 0.0, Unit::None).hide()];
    for (s, l) in ["A", "B", "C", "D"].iter().enumerate() {
        let s = s as u32;
        v.push(Param::new(NUM + s, leak(format!("Num {l}")), 1.0, 32.0, 16.0, Unit::None));
        v.push(Param::menu(TRIG + s, leak(format!("Trigger Mode {l}")), PLAY_MODES, 1.0));
        v.push(Param::menu(GMODE + s, leak(format!("Glide Mode {l}")), GLIDE_MODES, 0.0));
        v.push(Param::new(GLIDE + s, leak(format!("Glide {l}")), 0.0, 2.0, 0.0, Unit::Seconds));
        v.push(Param::new(OWN + s, leak(format!("Own Voice {l}")), 0.0, 1.0, 0.0, Unit::OnOff).hide());
    }
    v
}

/// What the voice section sets per source (copied into the shared note state).
#[derive(Clone, Copy, Debug)]
pub struct Cfg {
    pub own: [bool; 4],
    pub num: [u8; 4],
    pub trig: [u8; 4],
    pub gtime: [bool; 4],
    pub glide: [f32; 4],
}

impl Default for Cfg {
    fn default() -> Self {
        Cfg { own: [false; 4], num: [32; 4], trig: [1; 4], gtime: [false; 4], glide: [0.0; 4] }
    }
}

impl Cfg {
    pub fn read(get: &dyn Fn(u32) -> f32) -> Cfg {
        let mut c = Cfg::default();
        for s in 0..4 {
            let k = s as u32;
            c.own[s] = get(OWN + k) >= 0.5;
            c.num[s] = get(NUM + k).round().clamp(1.0, 32.0) as u8;
            c.trig[s] = get(TRIG + k).round().clamp(0.0, 2.0) as u8;
            c.gtime[s] = get(GMODE + k) >= 0.5;
            c.glide[s] = get(GLIDE + k);
        }
        c
    }

    /// Source s's Trigger Mode: its own, else the global one.
    pub fn trig_of(&self, s: usize, global: u8) -> u8 {
        if self.own[s] { self.trig[s] } else { global }
    }
}

/// Where a source's glide starts, by its Trigger Mode (Legato glides only into held notes).
pub fn from_for(trig: u8, held_before: bool, last: f32) -> f32 {
    if trig != 2 || held_before { last } else { f32::NAN }
}

/// Whether source s restarts (oscillators, grains, sampler position) when a voice starts.
/// `was`: the voice was already sounding, `voice_legato`: it plays on without a trigger.
pub fn restarts(was: bool, voice_legato: bool, own: bool, trig: u8) -> bool {
    if !was {
        return true;
    }
    if own {
        match trig {
            1 => true,
            2 => false,
            _ => !voice_legato,
        }
    } else {
        !voice_legato
    }
}

impl Alchemy {
    /// The sounding voices' (note, each source's glided pitch, sources silenced by their Num).
    pub fn source_states(&self) -> Vec<(u8, [f32; 4], u8)> {
        self.poly.voices.iter().filter(|v| v.on && !v.killing).map(|v| (v.note, v.sp, v.vmute)).collect()
    }

    /// The sounding voices' (note, own aftertouch, own mod wheel) (NaN: the channel-wide one).
    pub fn voice_controls(&self) -> Vec<(u8, f32, f32)> {
        self.poly.voices.iter().filter(|v| v.on && !v.killing).map(|v| (v.note, v.pat, v.cc1)).collect()
    }

    /// Num per source: when more voices than a source's Num sound it, the oldest voices' source
    /// goes silent.
    pub(super) fn source_poly(&mut self) {
        for s in 0..4 {
            if !self.sh.vs.own[s] {
                for v in &mut self.poly.voices {
                    v.vmute &= !(1 << s);
                }
                continue;
            }
            let n = self.sh.vs.num[s] as usize;
            let mut idx: Vec<usize> = (0..self.poly.voices.len())
                .filter(|&i| {
                    let v = &self.poly.voices[i];
                    v.on && !v.killing && v.smask & (1 << s) != 0 && v.vmute & (1 << s) == 0
                })
                .collect();
            if idx.len() > n {
                idx.sort_by(|&a, &b| self.poly.voices[b].age.total_cmp(&self.poly.voices[a].age));
                let over = idx.len() - n;
                for &i in &idx[..over] {
                    self.poly.voices[i].vmute |= 1 << s;
                }
            }
        }
    }

    /// The glide start for every source (and the global one) for a note about to start.
    pub(super) fn set_from(&mut self, held_before: bool, last: f32, always: bool) {
        let g = self.p(371).round() as u8;
        self.sh.from = if always { last } else { from_for(g, held_before, last) };
        for s in 0..4 {
            let t = self.sh.vs.trig_of(s, g);
            self.sh.sfrom[s] = if always { last } else { from_for(t, held_before, last) };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn ids_map() {
        assert_eq!(pid(0, 376), 376);
        assert_eq!(pid(2, 376), NUM + 1);
        assert_eq!(pid(4, 98), GLIDE + 3);
        assert_eq!(pid(1, VOICE + 1), GMODE);
    }
    #[test]
    fn trigger_rules() {
        assert!(from_for(0, false, 60.0).is_finite());
        assert!(from_for(2, false, 60.0).is_nan());
        assert!(from_for(2, true, 60.0).is_finite());
        assert!(restarts(true, true, true, 1));
        assert!(!restarts(true, false, true, 2));
        assert!(!restarts(true, true, false, 1));
    }
}
