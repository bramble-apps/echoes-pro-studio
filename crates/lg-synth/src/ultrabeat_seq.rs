//! Ultrabeat's step data: one `Cell` is the sequence of one drum sound in one pattern (up to 32
//! steps with trigger, accent, velocity and gate sections, and up to four lanes of per-step
//! parameter offsets). A cell packs into 64 small whole numbers ("words") so it can live in the
//! plug-in's parameter list and be saved with the project and with settings; an empty cell is
//! all zeros.

use crate::dsp::Rng;

#[derive(Clone, Debug, PartialEq)]
pub struct Cell {
    /// Per step: bit 0 trigger, bit 1 accent, bits 2..5 inverted gate sections, bits 6..11
    /// velocity (relative to the default).
    pub steps: [u16; 32],
    /// Per lane: automated parameter number + 1 (0: unused).
    pub lane: [u8; 4],
    /// Per lane and step: offset −32…31 (steps of 1/31 of the parameter's range).
    pub offs: [[i8; 32]; 4],
    /// Bits 0..3: lane muted, bits 4..7: lane soloed.
    pub flags: u8,
    /// Lanes beyond the first four (any automatable parameter of the sound can have one).
    pub ext: Vec<ExtLane>,
}

/// One more lane of step automation (lane number 4 and up).
#[derive(Clone, Debug, PartialEq)]
pub struct ExtLane {
    /// Automated parameter number + 1 (0: unused).
    pub param: u8,
    pub offs: [i8; 32],
    /// Bit 0: muted, bit 1: soloed.
    pub flags: u8,
}

impl Default for ExtLane {
    fn default() -> ExtLane {
        ExtLane { param: 0, offs: [0; 32], flags: 0 }
    }
}

impl ExtLane {
    fn is_empty(&self) -> bool {
        *self == ExtLane::default()
    }
}

/// The most extra lanes in a cell (with the first four: 256, more than the parameters).
pub const EXT_MAX: usize = 252;
/// Words per extra lane: 0 the parameter, 1…8 the offsets, 9 the flags.
pub const EXT_STRIDE: usize = 16;

fn pack_offs(o: &[i8; 32], j: usize) -> f32 {
    let mut x = 0u32;
    for q in 0..4 {
        x |= ((o[(j - 1) * 4 + q] as u8 & 63) as u32) << (6 * q);
    }
    x as f32
}

fn unpack_offs(o: &mut [i8; 32], j: usize, x: u32) {
    for q in 0..4 {
        let v = ((x >> (6 * q)) & 63) as u8;
        o[(j - 1) * 4 + q] = ((v << 2) as i8) >> 2;
    }
}

impl Default for Cell {
    fn default() -> Cell {
        Cell { steps: [0; 32], lane: [0; 4], offs: [[0; 32]; 4], flags: 0, ext: Vec::new() }
    }
}

const VEL_DEFAULT: i32 = 48;

impl Cell {
    pub fn is_empty(&self) -> bool {
        self.steps == [0; 32] && self.lane == [0; 4] && self.offs == [[0; 32]; 4] && self.flags == 0 && self.ext.iter().all(|e| e.is_empty())
    }
    pub fn trig(&self, i: usize) -> bool {
        self.steps[i] & 1 != 0
    }
    pub fn set_trig(&mut self, i: usize, on: bool) {
        self.steps[i] = (self.steps[i] & !1) | on as u16;
    }
    pub fn accent(&self, i: usize) -> bool {
        self.steps[i] & 2 != 0
    }
    pub fn set_accent(&mut self, i: usize, on: bool) {
        self.steps[i] = (self.steps[i] & !2) | ((on as u16) << 1);
    }
    /// The active gate sections (bit k: section k of four).
    pub fn gate(&self, i: usize) -> u8 {
        (!(self.steps[i] >> 2) & 0xf) as u8
    }
    pub fn set_gate(&mut self, i: usize, mask: u8) {
        self.steps[i] = (self.steps[i] & !(0xf << 2)) | ((!(mask as u16) & 0xf) << 2);
    }
    /// The gate length as a fraction of the step.
    pub fn gate_len(&self, i: usize) -> f32 {
        (self.gate(i).count_ones().max(1)) as f32 / 4.0
    }
    /// Velocity 0…1 (the default step is 75 percent).
    pub fn vel(&self, i: usize) -> f32 {
        let rel = ((self.steps[i] >> 6) & 63) as i32;
        (((rel + VEL_DEFAULT) & 63) as f32 + 1.0) / 64.0
    }
    pub fn set_vel(&mut self, i: usize, v: f32) {
        let v6 = ((v.clamp(0.0, 1.0) * 64.0 - 1.0).round() as i32).clamp(0, 63);
        let rel = ((v6 - VEL_DEFAULT) & 63) as u16;
        self.steps[i] = (self.steps[i] & 0x3f) | (rel << 6);
    }
    /// Resets velocity and gate of every step to the default (triggers and accents stay).
    pub fn reset_vel_gate(&mut self) {
        for s in &mut self.steps {
            *s &= 3;
        }
    }
    pub fn lane_index(&self, k: u32) -> Option<usize> {
        (0..self.lane_slots()).find(|&l| self.lane_param(l) as u32 == k + 1)
    }
    /// The lanes there are room for right now: the four fixed ones and the extra ones made so far.
    pub fn lane_slots(&self) -> usize {
        4 + self.ext.len()
    }
    /// Automated parameter number + 1 of lane `l` (0: unused).
    pub fn lane_param(&self, l: usize) -> u8 {
        if l < 4 { self.lane[l] } else { self.ext.get(l - 4).map_or(0, |e| e.param) }
    }
    pub fn off(&self, l: usize, i: usize) -> i8 {
        if l < 4 { self.offs[l][i] } else { self.ext.get(l - 4).map_or(0, |e| e.offs[i]) }
    }
    pub fn set_off(&mut self, l: usize, i: usize, v: i8) {
        if let Some(o) = self.offs_mut(l) {
            o[i] = v;
        }
    }
    fn offs_mut(&mut self, l: usize) -> Option<&mut [i8; 32]> {
        if l < 4 { Some(&mut self.offs[l]) } else { self.ext.get_mut(l - 4).map(|e| &mut e.offs) }
    }
    pub fn lane_muted(&self, l: usize) -> bool {
        if l < 4 { self.flags & (1 << l) != 0 } else { self.ext.get(l - 4).is_some_and(|e| e.flags & 1 != 0) }
    }
    pub fn lane_soloed(&self, l: usize) -> bool {
        if l < 4 { self.flags & (1 << (l + 4)) != 0 } else { self.ext.get(l - 4).is_some_and(|e| e.flags & 2 != 0) }
    }
    pub fn toggle_mute(&mut self, l: usize) {
        if l < 4 {
            self.flags ^= 1 << l;
        } else if let Some(e) = self.ext.get_mut(l - 4) {
            e.flags ^= 1;
        }
    }
    pub fn toggle_solo(&mut self, l: usize) {
        if l < 4 {
            self.flags ^= 1 << (l + 4);
        } else if let Some(e) = self.ext.get_mut(l - 4) {
            e.flags ^= 2;
        }
    }
    pub fn count(&self, len: usize) -> usize {
        (0..len.min(32)).filter(|&i| self.trig(i)).count()
    }

    // ---- packing

    pub fn word(&self, w: usize) -> f32 {
        match w {
            0..=15 => (self.steps[2 * w] as u32 | (self.steps[2 * w + 1] as u32) << 12) as f32,
            16..=51 => {
                let l = (w - 16) / 9;
                let j = (w - 16) % 9;
                if j == 0 {
                    self.lane[l] as f32
                } else {
                    let mut x = 0u32;
                    for q in 0..4 {
                        x |= ((self.offs[l][(j - 1) * 4 + q] as u8 & 63) as u32) << (6 * q);
                    }
                    x as f32
                }
            }
            52 => self.flags as f32,
            _ => 0.0,
        }
    }
    pub fn set_word(&mut self, w: usize, v: f32) {
        let x = v.max(0.0) as u32;
        match w {
            0..=15 => {
                self.steps[2 * w] = (x & 0xfff) as u16;
                self.steps[2 * w + 1] = ((x >> 12) & 0xfff) as u16;
            }
            16..=51 => {
                let l = (w - 16) / 9;
                let j = (w - 16) % 9;
                if j == 0 {
                    self.lane[l] = x.min(255) as u8;
                } else {
                    for q in 0..4 {
                        let o = ((x >> (6 * q)) & 63) as u8;
                        self.offs[l][(j - 1) * 4 + q] = ((o << 2) as i8) >> 2;
                    }
                }
            }
            52 => self.flags = x as u8,
            _ => {}
        }
    }
    pub fn words(&self) -> [f32; 64] {
        let mut a = [0.0; 64];
        for (w, x) in a.iter_mut().enumerate() {
            *x = self.word(w);
        }
        a
    }
    pub fn from_words(a: &[f32]) -> Cell {
        let mut c = Cell::default();
        for (w, x) in a.iter().enumerate().take(64) {
            c.set_word(w, *x);
        }
        c
    }

    // ---- the Trigger shortcut menu

    pub fn clear_triggers(&mut self) {
        for i in 0..32 {
            self.set_trig(i, false);
        }
    }
    /// Adds triggers every `per` steps starting at `at` (existing ones stay).
    pub fn add_every(&mut self, len: usize, per: usize, at: usize) {
        let per = per.max(1);
        let mut i = at;
        while i < len.min(32) {
            self.set_trig(i, true);
            i += per;
        }
    }
    pub fn reverse(&mut self, len: usize) {
        let n = len.min(32);
        self.steps[..n].reverse();
        for l in 0..4 {
            self.offs[l][..n].reverse();
        }
    }
    /// Moves every step by `by` (positive: to the right), wrapping inside the length.
    pub fn shift(&mut self, len: usize, by: i32) {
        let n = len.clamp(1, 32);
        let k = by.rem_euclid(n as i32) as usize;
        self.steps[..n].rotate_right(k);
        for l in 0..4 {
            self.offs[l][..n].rotate_right(k);
        }
    }
    /// Puts the same number of triggers at new random places.
    pub fn alter_randomly(&mut self, len: usize, rng: &mut Rng) {
        let n = len.clamp(1, 32);
        let c = self.count(n);
        for i in 0..n {
            self.set_trig(i, false);
        }
        self.place_random(n, c, rng);
    }
    /// Erases the triggers and creates `count` new ones.
    pub fn create_randomly(&mut self, len: usize, count: usize, rng: &mut Rng) {
        let n = len.clamp(1, 32);
        for i in 0..n {
            self.set_trig(i, false);
        }
        self.place_random(n, count.min(n), rng);
    }
    fn place_random(&mut self, n: usize, count: usize, rng: &mut Rng) {
        let mut left = count;
        let mut guard = 0;
        while left > 0 && guard < 4000 {
            guard += 1;
            let i = (rng.next_u32() % n as u32) as usize;
            if !self.trig(i) {
                self.set_trig(i, true);
                left -= 1;
            }
        }
    }
    /// Alter Vel / Alter Gate: random changes to the values the steps already have.
    pub fn alter_vel(&mut self, len: usize, rng: &mut Rng) {
        for i in 0..len.min(32) {
            let v = (self.vel(i) + rng.bipolar() * 0.3).clamp(0.05, 1.0);
            self.set_vel(i, v);
        }
    }
    pub fn alter_gate(&mut self, len: usize, rng: &mut Rng) {
        for i in 0..len.min(32) {
            let c = (self.gate(i).count_ones() as i32 + (rng.bipolar() * 1.6).round() as i32).clamp(1, 4);
            self.set_gate(i, (1u8 << c) - 1);
        }
    }
    pub fn randomize_vel(&mut self, len: usize, rng: &mut Rng) {
        for i in 0..len.min(32) {
            self.set_vel(i, 0.1 + rng.unit() * 0.9);
        }
    }
    pub fn randomize_gate(&mut self, len: usize, rng: &mut Rng) {
        for i in 0..len.min(32) {
            let c = 1 + (rng.next_u32() % 4);
            self.set_gate(i, ((1u16 << c) - 1) as u8);
        }
    }

    // ---- step automation (the offset row)

    /// The lane of parameter `k`, made when it isn't there yet (None: no lane is left).
    pub fn lane_for(&mut self, k: u32) -> Option<usize> {
        if let Some(l) = self.lane_index(k) {
            return Some(l);
        }
        let p = (k + 1).min(255) as u8;
        if let Some(l) = self.lane.iter().position(|&x| x == 0) {
            self.lane[l] = p;
            self.offs[l] = [0; 32];
            return Some(l);
        }
        if let Some(e) = self.ext.iter().position(|e| e.param == 0) {
            self.ext[e] = ExtLane { param: p, ..ExtLane::default() };
            return Some(4 + e);
        }
        if self.ext.len() < EXT_MAX {
            self.ext.push(ExtLane { param: p, ..ExtLane::default() });
            return Some(3 + self.ext.len());
        }
        None
    }
    pub fn delete_lane(&mut self, l: usize) {
        if l < 4 {
            self.lane[l] = 0;
            self.offs[l] = [0; 32];
            self.flags &= !((1 << l) | (1 << (l + 4)));
        } else if let Some(e) = self.ext.get_mut(l - 4) {
            *e = ExtLane::default();
            while self.ext.last().is_some_and(|e| e.is_empty()) {
                self.ext.pop();
            }
        }
    }
    pub fn zero_lane(&mut self, l: usize) {
        if let Some(o) = self.offs_mut(l) {
            *o = [0; 32];
        }
    }
    pub fn alter_lane(&mut self, l: usize, len: usize, rng: &mut Rng) {
        if let Some(o) = self.offs_mut(l) {
            for i in 0..len.min(32) {
                o[i] = (o[i] as i32 + (rng.bipolar() * 10.0).round() as i32).clamp(-32, 31) as i8;
            }
        }
    }
    pub fn randomize_lane(&mut self, l: usize, len: usize, rng: &mut Rng) {
        if let Some(o) = self.offs_mut(l) {
            for i in 0..len.min(32) {
                o[i] = ((rng.unit() * 63.0).round() as i32 - 32).clamp(-32, 31) as i8;
            }
        }
    }
    /// Whether lane `l` is heard: not muted, and when some lane is soloed, only that one.
    pub fn lane_heard(&self, l: usize) -> bool {
        if self.lane_param(l) == 0 || self.lane_muted(l) {
            return false;
        }
        let solo = (self.flags >> 4) != 0 || self.ext.iter().any(|e| e.flags & 2 != 0);
        !solo || self.lane_soloed(l)
    }

    // ---- the extra lanes' words (stored apart from the first 64)

    pub fn ext_word(&self, e: usize, j: usize) -> f32 {
        let Some(x) = self.ext.get(e) else { return 0.0 };
        match j {
            0 => x.param as f32,
            1..=8 => pack_offs(&x.offs, j),
            9 => x.flags as f32,
            _ => 0.0,
        }
    }
    pub fn set_ext_word(&mut self, e: usize, j: usize, v: f32) {
        let x = v.max(0.0) as u32;
        if x == 0 && e >= self.ext.len() || e >= EXT_MAX || j > 9 {
            return;
        }
        while self.ext.len() <= e {
            self.ext.push(ExtLane::default());
        }
        let l = &mut self.ext[e];
        match j {
            0 => l.param = x.min(255) as u8,
            1..=8 => unpack_offs(&mut l.offs, j, x),
            _ => l.flags = (x & 3) as u8,
        }
    }
}
