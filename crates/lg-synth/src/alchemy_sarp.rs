//! Alchemy's per-source arpeggiators: with the arpeggiator set to A–D (not All) each source has
//! its own arpeggiator (own settings and pattern choice), the sources without one (Mode Off, or
//! keys above its Split) play the keys directly. It needs Num of at least 2 voices.
//! A child module of alchemy.rs (it works on the instrument's private state).

use super::*;
use crate::alchemy_arp as aa;

pub(super) struct SArp {
    pub cfg: aa::ArpCfg,
    pub arp: aa::Arp,
}

pub(super) fn new_set() -> Box<[SArp; 4]> {
    Box::new([0, 1, 2, 3].map(|_| SArp { cfg: Default::default(), arp: Default::default() }))
}

impl Alchemy {
    /// The sounding voices' (note, origin, source mask) — origin 0 a key, 1–4 arpeggiator A–D.
    pub fn voice_origins(&self) -> Vec<(u8, u8, u8)> {
        self.poly.voices.iter().filter(|v| v.on && !v.killing && v.held).map(|v| (v.note, v.origin, v.smask)).collect()
    }

    /// Per-source arpeggiators are in use (A–D picked, and at least two voices).
    pub(super) fn per_source(&self) -> bool {
        self.arp_sel != 0 && self.poly.max >= 2
    }

    pub(super) fn read_sarp(&mut self, s: usize) {
        let params = &self.params;
        let sel = s + 1;
        self.sarps[s].cfg.read_knobs(&|i| params.get(aa::sel_id(sel, i)));
        for p in 0..aa::PATTERNS {
            self.sarps[s].cfg.read_pattern(p, &|i| params.get(i));
        }
    }

    pub(super) fn read_sarps(&mut self) {
        self.arp_sel = (self.params.get(aa::ARP_SEL).round().clamp(0.0, 4.0)) as usize;
        for s in 0..4 {
            self.read_sarp(s);
        }
    }

    /// A parameter changed: true when it belonged to the arpeggiators' per-source state.
    pub(super) fn sarp_changed(&mut self, id: u32) -> bool {
        if id == aa::ARP_SEL {
            self.stop_arps();
            self.arp_sel = (self.params.get(aa::ARP_SEL).round().clamp(0.0, 4.0)) as usize;
            return true;
        }
        if let Some((sel, _)) = aa::split_id(id) {
            self.read_sarp(sel - 1);
            return true;
        }
        if (aa::PAT..aa::PAT + aa::PAT_STRIDE * aa::PATTERNS as u32).contains(&id) {
            let pi = ((id - aa::PAT) / aa::PAT_STRIDE) as usize;
            for s in 0..4 {
                let params = &self.params;
                self.sarps[s].cfg.read_pattern(pi, &|i| params.get(i));
            }
        }
        false
    }

    /// Setting Latch to anything but Off turns the arpeggiator on (Up) if its Mode is Off.
    pub(super) fn latch_turns_on(&mut self, id: u32, v: f32) {
        let (sel, base) = aa::split_id(id).unwrap_or((0, id));
        if base == aa::LATCH && v >= 0.5 {
            let mid = aa::sel_id(sel, aa::MODE);
            if self.params.get(mid) < 0.5 {
                self.params.set(mid, 1.0);
            }
        }
    }

    /// Plays a note on the sources in `mask`; `origin`: 0 a key, 1–4 an arpeggiator.
    pub(super) fn play_masked(&mut self, pitch: u8, vel: u8, mask: u8, origin: u8) {
        let trig = self.p(371).round() as u8;
        self.sh.smask = mask;
        self.sh.origin = origin;
        self.sh.phs = self.phs;
        self.sh.ams = self.ams;
        self.sh.from = if trig != 2 { self.last } else { f32::NAN };
        self.zone_hits(pitch, vel, false);
        self.poly.stacking = true;
        self.poly.note_on(pitch, vel, &self.sh, &self.ch.ctl);
        self.poly.stacking = false;
        self.group_poly();
        self.last = pitch as f32;
        self.sh.from = f32::NAN;
        self.sh.retrig = true;
        self.sh.smask = 15;
        self.sh.origin = 0;
    }

    /// Lets go of the voices of `pitch` that came from `origin`.
    pub(super) fn release_origin(&mut self, pitch: u8, origin: u8) {
        let vel = self.keys[..self.nkeys].iter().find(|e| e.0 == pitch).map(|e| e.1).unwrap_or(64);
        self.zone_hits(pitch, vel, true);
        let (sh, ctl) = (&self.sh, &self.ch.ctl);
        for v in self.poly.voices.iter_mut() {
            if v.on && v.held && !v.killing && v.note == pitch && v.origin == origin {
                v.release(sh, ctl);
            }
        }
    }

    /// A key goes down with per-source arpeggiators.
    pub(super) fn sarp_note_on(&mut self, pitch: u8, velocity: u8) {
        let mut direct = 0u8;
        let (beats, bpm, playing) = (self.mg.beats, self.bpm, self.playing);
        for s in 0..4 {
            let a = &mut self.sarps[s];
            if a.cfg.mode != 0 {
                let was = a.arp.held();
                if a.arp.note_on(&a.cfg, pitch, velocity, beats, bpm, playing) {
                    if was == 0 {
                        self.mg.arp_count = 0;
                    }
                    continue;
                }
            }
            direct |= 1 << s;
        }
        self.extra.held += 1;
        if direct != 0 {
            self.sh.note_pan = 0.0;
            self.sh.arp_mod = [0.0; 2];
            self.count_note();
            self.mg.held = self.extra.held;
            self.direct_keys |= 1u128 << (pitch & 127);
            self.play_masked(pitch, velocity, direct, 0);
        }
    }

    pub(super) fn sarp_note_off(&mut self, pitch: u8) {
        for s in 0..4 {
            let a = &mut self.sarps[s];
            if a.cfg.mode != 0 {
                a.arp.note_off(&a.cfg, pitch);
            }
        }
        self.release_origin(pitch, 0);
    }

    /// Stops every arpeggiator (the global one and A–D), letting go of what they play.
    pub(super) fn stop_arps(&mut self) {
        let mut ev = [aa::ArpEv::Off(0); 32];
        let k = self.arp.clear(&mut ev);
        for e in &ev[..k] {
            if let aa::ArpEv::Off(p) = *e {
                self.play_off(p);
            }
        }
        for s in 0..4 {
            let k = self.sarps[s].arp.clear(&mut ev);
            for e in &ev[..k] {
                if let aa::ArpEv::Off(p) = *e {
                    self.release_origin(p, 1 + s as u8);
                }
            }
        }
    }

    /// Runs the A–D arpeggiators for `dt` seconds (their knobs as the modulation section moves them).
    pub(super) fn sarp_advance(&mut self, dt: f32) {
        if self.arp.running {
            // the All arpeggiator was left running when A–D were picked
            let mut ev = [aa::ArpEv::Off(0); 32];
            let k = self.arp.clear(&mut ev);
            for e in &ev[..k] {
                if let aa::ArpEv::Off(p) = *e {
                    self.play_off(p);
                }
            }
        }
        for s in 0..4 {
            if self.sarps[s].cfg.mode == 0 && !self.sarps[s].arp.running {
                continue;
            }
            let sel = s + 1;
            let mut ev = [aa::ArpEv::Off(0); 32];
            let k;
            {
                let ov = &self.mg.ov;
                let pr = &self.params;
                let c = &mut self.sarps[s].cfg;
                let keep = (c.mode, c.pattern, c.rate, c.length, c.swing, c.octaves, c.note_vel);
                if ov.n > 0 {
                    let m = |id: u32| {
                        let id = aa::sel_id(sel, id);
                        let (lo, hi) = pr.def(id).map(|d| (d.min, d.max)).unwrap_or((0.0, 1.0));
                        ov.apply(id, pr.get(id), lo, hi)
                    };
                    c.mode = m(aa::MODE).round() as u8;
                    c.pattern = (m(aa::PATTERN).round().clamp(1.0, 16.0) as usize) - 1;
                    c.rate = (m(aa::RATE).round().max(0.0) as usize).min(aa::RATES.len() - 1);
                    c.length = m(aa::LENGTH);
                    c.swing = m(aa::SWING);
                    c.octaves = m(aa::OCTAVE).round().clamp(1.0, 4.0) as u8;
                    c.note_vel = m(aa::NOTE_VEL);
                }
                let a = &mut self.sarps[s];
                k = if a.cfg.mode == 0 { a.arp.clear(&mut ev) } else { a.arp.advance(&a.cfg, dt, self.bpm, &mut ev) };
                let c = &mut a.cfg;
                (c.mode, c.pattern, c.rate, c.length, c.swing, c.octaves, c.note_vel) = keep;
            }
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
                        self.phs[s] = self.sh.playhead;
                        self.ams[s] = [nt.m1, nt.m2];
                        self.play_masked(nt.pitch, nt.vel, 1 << s, 1 + s as u8);
                    }
                    aa::ArpEv::Off(p) => self.release_origin(p, 1 + s as u8),
                }
            }
        }
    }
}
