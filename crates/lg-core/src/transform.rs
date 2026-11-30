//! Logic's MIDI Transform window (Window ▸ Open MIDI Transform, ⌘9; Functions ▸ MIDI Transform):
//! Select Conditions and Operations on each note's Position, Pitch, Velocity, Length and
//! Channel, and Logic's presets (Fixed Velocity, Humanize, Crescendo, Half / Double Speed,
//! Reverse Position, Quantize Note Length…). Select Only picks the notes that meet the
//! conditions, Operate Only changes the selected notes that meet them, Select and Operate does
//! both.

use crate::events::{Note, PPQ};

/// The note parameters the window has rows for.
pub const PARAMS: [&str; 5] = ["Position", "Pitch", "Velocity", "Length", "Channel"];

/// A Select Condition (Logic's: All, =, ≠, <, >, Inside, Outside).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Cond {
    All,
    Equal(i64),
    Unequal(i64),
    Smaller(i64),
    Greater(i64),
    Inside(i64, i64),
    Outside(i64, i64),
    /// The value through the window's map, then Inside the range.
    Map(i64, i64),
}

impl Cond {
    pub const NAMES: [&'static str; 8] = ["All", "=", "Unequal", "Smaller/Equal", "Larger/Equal", "Inside", "Outside", "Map"];

    pub fn index(&self) -> usize {
        match self {
            Cond::All => 0,
            Cond::Equal(_) => 1,
            Cond::Unequal(_) => 2,
            Cond::Smaller(_) => 3,
            Cond::Greater(_) => 4,
            Cond::Inside(..) => 5,
            Cond::Outside(..) => 6,
            Cond::Map(..) => 7,
        }
    }

    /// The condition `i` (NAMES order) keeping this one's values.
    pub fn with_index(&self, i: usize) -> Cond {
        let (a, b) = self.values();
        match i {
            1 => Cond::Equal(a),
            2 => Cond::Unequal(a),
            3 => Cond::Smaller(a),
            4 => Cond::Greater(a),
            5 => Cond::Inside(a, b),
            6 => Cond::Outside(a, b),
            7 => Cond::Map(a, b),
            _ => Cond::All,
        }
    }

    pub fn values(&self) -> (i64, i64) {
        match *self {
            Cond::All => (0, 0),
            Cond::Equal(a) | Cond::Unequal(a) | Cond::Smaller(a) | Cond::Greater(a) => (a, a),
            Cond::Inside(a, b) | Cond::Outside(a, b) | Cond::Map(a, b) => (a, b),
        }
    }

    pub fn set_values(&mut self, a: i64, b: i64) {
        *self = match *self {
            Cond::All => Cond::All,
            Cond::Equal(_) => Cond::Equal(a),
            Cond::Unequal(_) => Cond::Unequal(a),
            Cond::Smaller(_) => Cond::Smaller(a),
            Cond::Greater(_) => Cond::Greater(a),
            Cond::Inside(..) => Cond::Inside(a, b),
            Cond::Outside(..) => Cond::Outside(a, b),
            Cond::Map(..) => Cond::Map(a, b),
        };
    }

    /// How many values it takes.
    pub fn arity(&self) -> usize {
        match self {
            Cond::All => 0,
            Cond::Inside(..) | Cond::Outside(..) | Cond::Map(..) => 2,
            _ => 1,
        }
    }

    pub fn test(&self, v: i64) -> bool {
        match *self {
            Cond::All => true,
            Cond::Equal(a) => v == a,
            Cond::Unequal(a) => v != a,
            Cond::Smaller(a) => v <= a,
            Cond::Greater(a) => v >= a,
            Cond::Inside(a, b) | Cond::Map(a, b) => v >= a.min(b) && v <= a.max(b),
            Cond::Outside(a, b) => v < a.min(b) || v > a.max(b),
        }
    }

    /// The test with the map applied first (Map).
    pub fn test_mapped(&self, v: i64, map: &[u8]) -> bool {
        match self {
            Cond::Map(..) => self.test(map_value(map, v)),
            _ => self.test(v),
        }
    }
}

/// An Operation (Logic's names). Values are in the parameter's own units (ticks, MIDI values);
/// Mul / Div / Scale / Expo take a factor.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Op {
    Thru,
    Fix(i64),
    Add(i64),
    Sub(i64),
    /// Raises values below it to it.
    Min(i64),
    /// Caps values above it at it.
    Max(i64),
    Flip(i64),
    Mul(f64),
    Div(f64),
    Scale(f64, i64),
    Range(i64, i64),
    Rand(i64, i64),
    PlusMinusRand(i64),
    Quantize(i64),
    QUp(i64),
    Expo(f64),
    /// From the first selected note's value to the last's, by position.
    Crescendo(i64, i64),
    /// Mirrored within the selected notes' range.
    Reverse,
    /// Like Crescendo, the values' differences kept.
    RelCres(i64, i64),
    /// Through the window's map.
    UseMap,
}

impl Op {
    pub const NAMES: [&'static str; 20] = ["Thru", "Fix", "Add", "Sub", "Min", "Max", "Flip", "Mul", "Div", "Scale", "Range", "Random", "+- Rand", "Quantize", "Q Up", "Expo", "Crescendo", "Reverse", "Rel.Cres", "Use Map"];

    pub fn index(&self) -> usize {
        match self {
            Op::Thru => 0,
            Op::Fix(_) => 1,
            Op::Add(_) => 2,
            Op::Sub(_) => 3,
            Op::Min(_) => 4,
            Op::Max(_) => 5,
            Op::Flip(_) => 6,
            Op::Mul(_) => 7,
            Op::Div(_) => 8,
            Op::Scale(..) => 9,
            Op::Range(..) => 10,
            Op::Rand(..) => 11,
            Op::PlusMinusRand(_) => 12,
            Op::Quantize(_) => 13,
            Op::QUp(_) => 14,
            Op::Expo(_) => 15,
            Op::Crescendo(..) => 16,
            Op::Reverse => 17,
            Op::RelCres(..) => 18,
            Op::UseMap => 19,
        }
    }

    /// The operation `i` (NAMES order), keeping this one's values where they fit.
    pub fn with_index(&self, i: usize) -> Op {
        let (a, b) = self.values();
        let f = self.factor();
        match i {
            1 => Op::Fix(a),
            2 => Op::Add(a),
            3 => Op::Sub(a),
            4 => Op::Min(a),
            5 => Op::Max(a),
            6 => Op::Flip(a),
            7 => Op::Mul(f),
            8 => Op::Div(f),
            9 => Op::Scale(f, a),
            10 => Op::Range(a, b),
            11 => Op::Rand(a, b),
            12 => Op::PlusMinusRand(a),
            13 => Op::Quantize(a.max(1)),
            14 => Op::QUp(a.max(1)),
            15 => Op::Expo(f),
            16 => Op::Crescendo(a, b),
            17 => Op::Reverse,
            18 => Op::RelCres(a, b),
            19 => Op::UseMap,
            _ => Op::Thru,
        }
    }

    pub fn values(&self) -> (i64, i64) {
        match *self {
            Op::Fix(a) | Op::Add(a) | Op::Sub(a) | Op::Min(a) | Op::Max(a) | Op::Flip(a) | Op::PlusMinusRand(a) | Op::Quantize(a) | Op::QUp(a) | Op::Scale(_, a) => (a, a),
            Op::Range(a, b) | Op::Rand(a, b) | Op::Crescendo(a, b) | Op::RelCres(a, b) => (a, b),
            _ => (0, 0),
        }
    }

    pub fn factor(&self) -> f64 {
        match *self {
            Op::Mul(f) | Op::Div(f) | Op::Scale(f, _) | Op::Expo(f) => f,
            _ => 1.0,
        }
    }

    pub fn set_values(&mut self, a: i64, b: i64, f: f64) {
        *self = match *self {
            Op::Thru => Op::Thru,
            Op::Fix(_) => Op::Fix(a),
            Op::Add(_) => Op::Add(a),
            Op::Sub(_) => Op::Sub(a),
            Op::Min(_) => Op::Min(a),
            Op::Max(_) => Op::Max(a),
            Op::Flip(_) => Op::Flip(a),
            Op::Mul(_) => Op::Mul(f),
            Op::Div(_) => Op::Div(f),
            Op::Scale(..) => Op::Scale(f, a),
            Op::Range(..) => Op::Range(a, b),
            Op::Rand(..) => Op::Rand(a, b),
            Op::PlusMinusRand(_) => Op::PlusMinusRand(a),
            Op::Quantize(_) => Op::Quantize(a.max(1)),
            Op::QUp(_) => Op::QUp(a.max(1)),
            Op::Expo(_) => Op::Expo(f),
            Op::Crescendo(..) => Op::Crescendo(a, b),
            Op::Reverse => Op::Reverse,
            Op::RelCres(..) => Op::RelCres(a, b),
            Op::UseMap => Op::UseMap,
        };
    }

    /// What values it shows: (integers, has a factor).
    pub fn shape(&self) -> (usize, bool) {
        match self {
            Op::Thru | Op::Reverse | Op::UseMap => (0, false),
            Op::Mul(_) | Op::Div(_) | Op::Expo(_) => (0, true),
            Op::Scale(..) => (1, true),
            Op::Range(..) | Op::Rand(..) | Op::Crescendo(..) | Op::RelCres(..) => (2, false),
            _ => (1, false),
        }
    }
}

/// A small, seedable random source (xorshift), for Random and +- Rand.
#[derive(Clone, Debug)]
pub struct Rng(pub u64);

impl Rng {
    pub fn next(&mut self) -> u64 {
        let mut x = self.0.max(1);
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }

    /// In a..=b.
    pub fn range(&mut self, a: i64, b: i64) -> i64 {
        let (lo, hi) = (a.min(b), a.max(b));
        lo + (self.next() % ((hi - lo + 1) as u64)) as i64
    }
}

/// A Transform set: a name, the conditions and the operations, one per parameter (PARAMS).
#[derive(Clone, Debug, PartialEq)]
pub struct Transform {
    pub name: String,
    pub conds: [Cond; 5],
    pub ops: [Op; 5],
    /// Mode: 0 Apply operations to selected events, 1 … and delete unselected events,
    /// 2 Delete selected events, 3 Copy selected events, then apply operations.
    pub mode: u8,
    /// The map (128 values; 1:1 by default) for Map conditions and Use Map operations.
    pub map: Vec<u8>,
    /// The Subposition condition: ticks within the bar.
    pub sub: Cond,
    /// Options: Absolute Position (positions from the project's start, not the region's).
    pub absolute: bool,
    /// Options: Hide Unused Parameters.
    pub hide_unused: bool,
    /// Ticks per bar for Subposition (set by the caller).
    pub bar: u32,
    /// The project's time signature changes as (tick where a signature starts, ticks per bar):
    /// Subposition then counts within the real bars (empty: `bar` throughout).
    pub bars: Vec<(u32, u32)>,
    /// The Status condition: 0 All, else the event type (`STATUS`) it must be.
    pub status: u8,
    /// The Status operation: 0 Thru, else Fix to that event type.
    pub status_fix: u8,
    /// Exchanged values: each parameter takes the value of `route[p]` (Channel, Data Byte 1 and
    /// Data Byte 2 among each other; identity: none).
    pub route: [u8; 5],
    /// Scale 14 Bit PitchBd: on pitch bend events the Data Byte 1 operation works on the whole
    /// 14-bit value (-8192..8191), not on its two bytes.
    pub wide: bool,
    /// Random's range is the region's lowest to highest value of the column (Random Pitch).
    pub rand_region: bool,
    /// Status operation MapSet: the matching events control the map used by the later column
    /// operations: Data Byte 1 picks the position, Data Byte 2 the value there.
    pub map_set: bool,
}

pub const MODES: [&str; 4] = ["Apply operations to selected events", "Apply operations and delete unselected events", "Delete selected events", "Copy selected events, then apply operations"];

/// The map's value for `v` (values outside 0..127 pass).
pub fn map_value(map: &[u8], v: i64) -> i64 {
    if (0..128).contains(&v) {
        map.get(v as usize).map_or(v, |m| *m as i64)
    } else {
        v
    }
}

pub fn identity_map() -> Vec<u8> {
    (0..128u8).collect()
}

impl Transform {
    pub fn new(name: &str) -> Transform {
        Transform { name: name.to_string(), conds: [Cond::All; 5], ops: [Op::Thru; 5], mode: 0, map: identity_map(), sub: Cond::All, absolute: false, hide_unused: true, bar: 3840, bars: Vec::new(), status: 0, status_fix: 0, route: [0, 1, 2, 3, 4], wide: false, rand_region: false, map_set: false }
    }

    fn with(mut self, param: usize, op: Op) -> Transform {
        self.ops[param] = op;
        self
    }

    /// The note's value for a parameter (Position relative to `origin`).
    fn get(n: &Note, p: usize, origin: u32) -> i64 {
        match p {
            0 => n.pos as i64 - origin as i64,
            1 => n.pitch as i64,
            2 => n.velocity as i64,
            3 => n.len as i64,
            _ => n.channel as i64 + 1,
        }
    }

    fn put(n: &mut Note, p: usize, v: i64, origin: u32) {
        match p {
            0 => n.pos = (origin as i64 + v).max(0) as u32,
            1 => n.pitch = v.clamp(0, 127) as u8,
            2 => n.velocity = v.clamp(1, 127) as u8,
            3 => n.len = v.max(1) as u32,
            _ => n.channel = (v.clamp(1, 16) - 1) as u8,
        }
    }

    /// The operation for a column as it runs: Crescendo and Rel.Cres only work when the Position
    /// condition is Inside (their ramp runs over its range); otherwise they do nothing.
    pub fn op_for(&self, p: usize) -> Op {
        match self.ops[p] {
            Op::Crescendo(..) | Op::RelCres(..) if !matches!(self.conds[0], Cond::Inside(..)) => Op::Thru,
            o => o,
        }
    }

    /// The Subposition of a position: ticks into its bar (the real bars when `bars` is set,
    /// else `bar`-long bars counted from `o`).
    fn sub_of(&self, pos: u32, o: u32) -> i64 {
        if let Some(&(start, len)) = self.bars.iter().rev().find(|b| b.0 <= pos) {
            return ((pos - start) % len.max(1)) as i64;
        }
        (pos as i64 - o as i64).rem_euclid(self.bar.max(1) as i64)
    }

    /// Whether a note meets every condition (Position counted from `origin`, the region's start).
    pub fn matches(&self, n: &Note, origin: u32) -> bool {
        let o = if self.absolute { 0 } else { origin };
        let sub = self.sub_of(n.pos, o);
        (0..5).all(|p| self.conds[p].test_mapped(Self::get(n, p, o), &self.map)) && self.sub.test(sub)
    }

    /// Select Only: the notes that meet the conditions.
    pub fn select(&self, notes: &[Note], origin: u32) -> Vec<usize> {
        (0..notes.len()).filter(|&i| self.matches(&notes[i], origin)).collect()
    }

    /// Operate Only: the operations on the notes in `sel` that meet the conditions (all notes
    /// when `sel` is empty).
    pub fn operate(&self, notes: &mut [Note], sel: &[usize], origin: u32, rng: &mut Rng) {
        let chosen: Vec<usize> = crate::functions::targets(notes, sel).into_iter().filter(|&i| self.matches(&notes[i], origin)).collect();
        if chosen.is_empty() {
            return;
        }
        let before: Vec<Note> = notes.to_vec();
        // the selection's first and last position (Crescendo), each parameter's range (Reverse)
        let mut first = chosen.iter().map(|&i| before[i].pos).min().unwrap_or(0) as f64;
        let mut last = chosen.iter().map(|&i| before[i].pos).max().unwrap_or(0) as f64;
        // (a Position Inside condition: the ramp runs over its range)
        if let Cond::Inside(a, b) = self.conds[0] {
            let o = if self.absolute { 0 } else { origin } as f64;
            first = o + a.min(b) as f64;
            last = o + a.max(b) as f64;
        }
        for p in 0..5 {
            let mut op = self.op_for(p);
            if op == Op::Thru {
                continue;
            }
            if self.rand_region && matches!(op, Op::Rand(..)) && !before.is_empty() {
                // (the selected region's lowest and highest value)
                let all = |f: fn(i64, i64) -> i64| before.iter().map(|n| Self::get(n, p, origin)).reduce(f).unwrap_or(0);
                op = Op::Rand(all(i64::min), all(i64::max));
            }
            let lo = chosen.iter().map(|&i| Self::get(&before[i], p, origin)).min().unwrap_or(0);
            let hi = chosen.iter().map(|&i| Self::get(&before[i], p, origin)).max().unwrap_or(0);
            let mean = chosen.iter().map(|&i| Self::get(&before[i], p, origin)).sum::<i64>() as f64 / chosen.len().max(1) as f64;
            for &i in &chosen {
                let v = Self::get(&before[i], p, origin);
                let out = eval(op, v, before[i].pos as f64, (first, last), (lo, hi, mean), &self.map, rng);
                Self::put(&mut notes[i], p, out, origin);
            }
        }
    }

    /// The Mode's way on `notes`: the matching notes (of `sel`, or all when empty) operated on,
    /// the others deleted, the matching ones deleted, or copies of them operated on. Returns
    /// the selection after.
    pub fn apply(&self, notes: &mut Vec<Note>, sel: &[usize], origin: u32, rng: &mut Rng) -> Vec<usize> {
        let chosen: Vec<usize> = crate::functions::targets(notes, sel).into_iter().filter(|&i| self.matches(&notes[i], origin)).collect();
        match self.mode {
            1 => {
                let keep: Vec<Note> = chosen.iter().map(|&i| notes[i]).collect();
                *notes = keep;
                let all: Vec<usize> = (0..notes.len()).collect();
                self.operate_matched(notes, &all, origin, rng);
                all
            }
            2 => {
                let mut k = 0;
                notes.retain(|_| {
                    let del = chosen.contains(&k);
                    k += 1;
                    !del
                });
                Vec::new()
            }
            3 => {
                let n0 = notes.len();
                for &i in &chosen {
                    notes.push(notes[i]);
                }
                let copies: Vec<usize> = (n0..notes.len()).collect();
                self.operate_matched(notes, &copies, origin, rng);
                copies
            }
            _ => {
                self.operate_matched(notes, &chosen, origin, rng);
                chosen
            }
        }
    }

    /// The operations on `idx` (already matching: the conditions hold for them).
    fn operate_matched(&self, notes: &mut [Note], idx: &[usize], origin: u32, rng: &mut Rng) {
        if !idx.is_empty() {
            self.operate(notes, idx, origin, rng);
        }
    }

    /// Select and Operate: selects the matching notes, then operates on them. Returns the new
    /// selection.
    pub fn select_and_operate(&self, notes: &mut [Note], origin: u32, rng: &mut Rng) -> Vec<usize> {
        let sel = self.select(notes, origin);
        if !sel.is_empty() {
            self.operate(notes, &sel, origin, rng);
        }
        sel
    }
}

/// An operation on one value: `pos` the event's position, `span` the first and last position
/// (Crescendo), `stats` the chosen values' lowest, highest and mean.
fn eval(op: Op, v: i64, pos: f64, span: (f64, f64), stats: (i64, i64, f64), map: &[u8], rng: &mut Rng) -> i64 {
    let (first, last) = span;
    let (lo, hi, mean) = stats;
    match op {
        Op::Thru => v,
        Op::Fix(a) => a,
        Op::Add(a) => v + a,
        Op::Sub(a) => v - a,
        Op::Min(a) => v.max(a),
        Op::Max(a) => v.min(a),
        Op::Flip(a) => 2 * a - v,
        Op::Mul(f) => (v as f64 * f).round() as i64,
        Op::Div(f) => if f == 0.0 { v } else { (v as f64 / f).round() as i64 },
        Op::Scale(f, a) => (v as f64 * f).round() as i64 + a,
        Op::Range(a, b) => v.clamp(a.min(b), a.max(b)),
        Op::Rand(a, b) => rng.range(a, b),
        Op::PlusMinusRand(a) => v + rng.range(-a.abs(), a.abs()),
        Op::Quantize(q) => ((v as f64 / q.max(1) as f64).round() as i64) * q.max(1),
        Op::QUp(q) => (v + q.max(1) - 1).div_euclid(q.max(1)) * q.max(1),
        Op::Expo(f) => {
            // a curve over the parameter's MIDI range (velocity, pitch: 0..127); 0 and 127 stay.
            // Positive: exponential (1 + f the power), negative: logarithmic (its mirror), 0: linear
            let top = 127.0;
            let t = (v as f64 / top).clamp(0.0, 1.0);
            let k = 1.0 + f.abs();
            (top * if f >= 0.0 { t.powf(k) } else { 1.0 - (1.0 - t).powf(k) }).round() as i64
        }
        Op::Crescendo(a, b) => {
            let t = if last > first { (pos - first) / (last - first) } else { 0.0 };
            (a as f64 + (b - a) as f64 * t).round() as i64
        }
        Op::Reverse => lo + hi - v,
        Op::RelCres(a, b) => {
            let t = if last > first { ((pos - first) / (last - first)).clamp(0.0, 1.0) } else { 0.0 };
            (a as f64 + (b - a) as f64 * t + (v as f64 - mean)).round() as i64
        }
        Op::UseMap => map_value(map, v),
    }
}

// ---- every event type: the Status column, Fix to another type, exchanged values

/// The Status condition's and Fix operation's event types (Logic's: note, poly aftertouch,
/// control change, program change, aftertouch, pitch bend, meta, fader); 0xF0 meta and 0xF1
/// fader are Studio's codes for Logic's own events.
pub const STATUS: [(&str, u8); 8] = [("Note", 0x90), ("Poly Aftertouch", 0xA0), ("Control", 0xB0), ("Program", 0xC0), ("Aftertouch", 0xD0), ("Pitch Bend", 0xE0), ("Meta", 0xF0), ("Fader", 0xF1)];

/// Any event, as the MIDI Transform window sees it: Status, Position (song ticks), Channel
/// (0-15), Data Byte 1 (pitch, controller number), Data Byte 2 (velocity, value), Length (notes).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ev {
    pub kind: u8,
    pub pos: u32,
    pub ch: u8,
    pub d1: u8,
    pub d2: u8,
    pub len: u32,
}

impl Ev {
    pub fn of_note(n: &Note) -> Ev {
        Ev { kind: 0x90, pos: n.pos, ch: n.channel, d1: n.pitch, d2: n.velocity, len: n.len }
    }
    fn get(&self, p: usize, origin: u32) -> i64 {
        match p {
            0 => self.pos as i64 - origin as i64,
            1 => self.d1 as i64,
            2 => self.d2 as i64,
            3 => self.len as i64,
            _ => self.ch as i64 + 1,
        }
    }
    fn put(&mut self, p: usize, v: i64, origin: u32) {
        match p {
            0 => self.pos = (origin as i64 + v).max(0) as u32,
            1 => self.d1 = v.clamp(0, 127) as u8,
            2 => self.d2 = v.clamp(if self.kind == 0x90 { 1 } else { 0 }, 127) as u8,
            3 => self.len = v.max(1) as u32,
            _ => self.ch = (v.clamp(1, 16) - 1) as u8,
        }
    }
}

impl Transform {
    /// Whether the set needs every event type (a Status condition or Fix, or exchanged values).
    pub fn uses_status(&self) -> bool {
        self.status != 0 || self.status_fix != 0 || self.route != [0, 1, 2, 3, 4]
    }

    /// An event meets the Status condition and every other one (notes and other events).
    pub fn matches_ev(&self, e: &Ev, origin: u32) -> bool {
        let o = if self.absolute { 0 } else { origin };
        let sub = self.sub_of(e.pos, o);
        (self.status == 0 || self.status == e.kind) && (0..5).all(|p| (p == 3 && e.kind != 0x90) || self.conds[p].test_mapped(e.get(p, o), &self.map)) && self.sub.test(sub)
    }

    /// The Mode on all events (`sel`: indices to consider, empty = all): the exchanged values
    /// first (Channel, Data Byte 1, Data Byte 2 rerouted), then the operations, then Status Fix
    /// (a note made another type gives two events, its start and its end with value 0).
    /// Returns the indices of the events operated on (after).
    pub fn apply_events(&self, evs: &mut Vec<Ev>, sel: &[usize], origin: u32, rng: &mut Rng) -> Vec<usize> {
        if self.map_set {
            // the matching events write the map, then the columns run with it
            let mut t = self.clone();
            t.map_set = false;
            for e in evs.iter().filter(|e| self.matches_ev(e, origin)) {
                t.map[(e.d1 & 127) as usize] = e.d2 & 127;
            }
            return t.apply_events(evs, sel, origin, rng);
        }
        let scope: Vec<usize> = if sel.is_empty() { (0..evs.len()).collect() } else { sel.iter().copied().filter(|&i| i < evs.len()).collect() };
        let chosen: Vec<usize> = scope.into_iter().filter(|&i| self.matches_ev(&evs[i], origin)).collect();
        let targets: Vec<usize> = match self.mode {
            1 => {
                let keep: Vec<Ev> = chosen.iter().map(|&i| evs[i]).collect();
                *evs = keep;
                (0..evs.len()).collect()
            }
            2 => {
                let mut k = 0;
                evs.retain(|_| {
                    k += 1;
                    !chosen.contains(&(k - 1))
                });
                return Vec::new();
            }
            3 => {
                let n0 = evs.len();
                for &i in &chosen {
                    evs.push(evs[i]);
                }
                (n0..evs.len()).collect()
            }
            _ => chosen,
        };
        if targets.is_empty() {
            return targets;
        }
        let before = evs.clone();
        let o = if self.absolute { 0 } else { origin };
        let mut first = targets.iter().map(|&i| before[i].pos).min().unwrap_or(0) as f64;
        let mut last = targets.iter().map(|&i| before[i].pos).max().unwrap_or(0) as f64;
        if let Cond::Inside(a, b) = self.conds[0] {
            first = o as f64 + a.min(b) as f64;
            last = o as f64 + a.max(b) as f64;
        }
        // Scale 14 Bit PitchBd: pitch bend as one 14-bit value, Data Byte 1's operation on it
        let wide_ev = |e: &Ev| self.wide && e.kind == 0xE0;
        if self.wide {
            let op = self.op_for(1);
            let vals: Vec<(usize, i64)> = targets.iter().copied().filter(|&i| wide_ev(&before[i])).map(|i| (i, bend14(before[i].d1, before[i].d2))).collect();
            let lo = vals.iter().map(|v| v.1).min().unwrap_or(0);
            let hi = vals.iter().map(|v| v.1).max().unwrap_or(0);
            let mean = vals.iter().map(|v| v.1).sum::<i64>() as f64 / vals.len().max(1) as f64;
            if op != Op::Thru {
                for (i, v) in vals {
                    let out = eval(op, v, before[i].pos as f64, (first, last), (lo, hi, mean), &self.map, rng);
                    let (d1, d2) = bend14_split(out);
                    evs[i].d1 = d1;
                    evs[i].d2 = d2;
                }
            }
        }
        for p in 0..5 {
            let src = self.route[p] as usize;
            let mut op = self.op_for(p);
            if op == Op::Thru && src == p {
                continue;
            }
            if self.rand_region && matches!(op, Op::Rand(..)) {
                let notes: Vec<i64> = before.iter().filter(|e| e.kind == 0x90).map(|e| e.get(p, o)).collect();
                if let (Some(&l), Some(&h)) = (notes.iter().min(), notes.iter().max()) {
                    op = Op::Rand(l, h);
                }
            }
            let vals: Vec<i64> = targets.iter().map(|&i| before[i].get(src, o)).collect();
            let lo = vals.iter().copied().min().unwrap_or(0);
            let hi = vals.iter().copied().max().unwrap_or(0);
            let mean = vals.iter().sum::<i64>() as f64 / vals.len().max(1) as f64;
            for (k, &i) in targets.iter().enumerate() {
                if wide_ev(&before[i]) && (p == 1 || p == 2) {
                    continue;
                }
                let out = eval(op, vals[k], before[i].pos as f64, (first, last), (lo, hi, mean), &self.map, rng);
                evs[i].put(p, out, o);
            }
        }
        if self.status_fix != 0 {
            let mut ends = Vec::new();
            for &i in &targets {
                let e = evs[i];
                if e.kind == 0x90 && self.status_fix != 0x90 {
                    ends.push(Ev { kind: self.status_fix, pos: e.pos + e.len, d2: 0, len: 0, ..e });
                } else if e.kind != 0x90 && self.status_fix == 0x90 {
                    evs[i].len = (PPQ / 4).max(1);
                    evs[i].d2 = e.d2.max(1);
                }
                evs[i].kind = self.status_fix;
                if self.status_fix != 0x90 {
                    evs[i].len = 0;
                }
            }
            evs.extend(ends);
        }
        targets
    }
}

/// Logic's Transform presets (Functions ▸ MIDI Transform), in its menu order. Half / Double
/// Speed count positions from the selection's first note: see `origin_for`.
pub const PRESETS: [&str; 18] = [
    "Fixed Velocity",
    "Random Pitch",
    "Random Velocity",
    "Random Pitch, Velocity, Length",
    "Crescendo",
    "Scale 14bit PitchBd",
    "Double Speed",
    "Half Speed",
    "Humanize",
    "Reverse Position",
    "Reverse Pitch",
    "Transposition",
    "Exponential Velocity",
    "Velocity Limiter",
    "Fixed Note Length",
    "Maximum Note Length",
    "Minimum Note Length",
    "Quantize Note Length",
];

/// A preset's settings (the values are the window's starting values; change them there).
/// "Scale 14bit PitchBd": Status Pitch Bend, the Data Byte 1 operation Scale (factor, then the
/// value added) on the 14-bit value.
pub fn preset(name: &str) -> Option<Transform> {
    let t = Transform::new(name);
    let sixteenth = (PPQ / 4) as i64;
    Some(match name {
        "Fixed Velocity" => t.with(2, Op::Fix(100)),
        "Random Pitch" => {
            let mut t = t.with(1, Op::Rand(36, 96));
            t.rand_region = true;
            t
        }
        "Random Velocity" => t.with(2, Op::Rand(40, 127)),
        "Random Pitch, Velocity, Length" => t.with(1, Op::PlusMinusRand(12)).with(2, Op::PlusMinusRand(20)).with(3, Op::PlusMinusRand(60)),
        "Crescendo" => {
            // (the ramp runs over the Position Inside range: four bars)
            let mut t = t.with(2, Op::Crescendo(40, 120));
            t.conds[0] = Cond::Inside(0, 4 * 3840);
            t
        }
        "Scale 14bit PitchBd" => {
            let mut t = t.with(1, Op::Scale(1.0, 0));
            t.status = 0xE0;
            t.wide = true;
            t
        }
        "Double Speed" => t.with(0, Op::Div(2.0)).with(3, Op::Div(2.0)),
        "Half Speed" => t.with(0, Op::Mul(2.0)).with(3, Op::Mul(2.0)),
        "Humanize" => t.with(0, Op::PlusMinusRand(10)).with(2, Op::PlusMinusRand(10)).with(3, Op::PlusMinusRand(10)),
        "Reverse Position" => t.with(0, Op::Reverse),
        "Reverse Pitch" => t.with(1, Op::Flip(60)),
        "Transposition" => t.with(1, Op::Add(12)),
        "Exponential Velocity" => t.with(2, Op::Expo(1.0)),
        "Velocity Limiter" => t.with(2, Op::Max(110)),
        "Fixed Note Length" => t.with(3, Op::Fix(sixteenth)),
        "Maximum Note Length" => t.with(3, Op::Max(PPQ as i64)),
        "Minimum Note Length" => t.with(3, Op::Min(sixteenth)),
        "Quantize Note Length" => t.with(3, Op::Quantize(sixteenth)),
        _ => return None,
    })
}

/// Where a transform counts positions from: Half / Double Speed (Mul / Div on Position) from
/// the selection's first note, so the passage stays where it starts; the rest from the region's
/// start.
pub fn origin_for(t: &Transform, notes: &[Note], sel: &[usize], region_start: u32) -> u32 {
    if matches!(t.ops[0], Op::Mul(_) | Op::Div(_) | Op::Scale(..)) {
        crate::functions::targets(notes, sel).iter().map(|&i| notes[i].pos).min().unwrap_or(region_start)
    } else {
        region_start
    }
}

impl Transform {
    /// One line of text (user presets file): name, then each condition and operation by index
    /// and values.
    pub fn to_line(&self) -> String {
        let c: Vec<String> = self.conds.iter().map(|c| {
            let (a, b) = c.values();
            format!("{},{a},{b}", c.index())
        }).collect();
        let o: Vec<String> = self.ops.iter().map(|o| {
            let (a, b) = o.values();
            format!("{},{a},{b},{}", o.index(), o.factor())
        }).collect();
        let (sa, sb) = self.sub.values();
        let map: String = self.map.iter().map(|m| format!("{m:02x}")).collect();
        let route: Vec<String> = self.route.iter().map(|r| r.to_string()).collect();
        format!("{}\t{}\t{}\t{}\t{},{sa},{sb}\t{}\t{}\t{map}\t{},{},{},{},{}", self.name.replace('\t', " "), c.join(";"), o.join(";"), self.mode, self.sub.index(), self.absolute as u8, self.hide_unused as u8, self.status, self.status_fix, route.join(":"), self.wide as u8, self.rand_region as u8)
    }

    pub fn from_line(line: &str) -> Option<Transform> {
        let mut it = line.split('\t');
        let mut t = Transform::new(it.next()?);
        for (k, c) in it.next()?.split(';').enumerate().take(5) {
            let v: Vec<i64> = c.split(',').filter_map(|x| x.parse().ok()).collect();
            let mut cond = Cond::All.with_index(*v.first()? as usize);
            cond.set_values(*v.get(1)?, *v.get(2)?);
            t.conds[k] = cond;
        }
        for (k, o) in it.next()?.split(';').enumerate().take(5) {
            let v: Vec<&str> = o.split(',').collect();
            let num = |i: usize| v.get(i).and_then(|x| x.parse::<i64>().ok());
            let mut op = Op::Thru.with_index(num(0)? as usize);
            op.set_values(num(1)?, num(2)?, v.get(3)?.parse().ok()?);
            t.ops[k] = op;
        }
        // (newer lines: mode, subposition, options, map)
        if let Some(m) = it.next().and_then(|x| x.parse().ok()) {
            t.mode = m;
        }
        if let Some(sub) = it.next() {
            let v: Vec<i64> = sub.split(',').filter_map(|x| x.parse().ok()).collect();
            if v.len() == 3 {
                t.sub = Cond::All.with_index(v[0] as usize);
                t.sub.set_values(v[1], v[2]);
            }
        }
        if let Some(x) = it.next() {
            t.absolute = x == "1";
        }
        if let Some(x) = it.next() {
            t.hide_unused = x == "1";
        }
        if let Some(m) = it.next().filter(|m| m.len() == 256) {
            t.map = (0..128).filter_map(|i| u8::from_str_radix(&m[i * 2..i * 2 + 2], 16).ok()).collect();
            if t.map.len() != 128 {
                t.map = identity_map();
            }
        }
        if let Some(x) = it.next() {
            let v: Vec<&str> = x.split(',').collect();
            t.status = v.first().and_then(|s| s.parse().ok()).unwrap_or(0);
            t.status_fix = v.get(1).and_then(|s| s.parse().ok()).unwrap_or(0);
            let r: Vec<u8> = v.get(2).map_or(Vec::new(), |s| s.split(':').filter_map(|x| x.parse().ok()).collect());
            if r.len() == 5 && r.iter().all(|&x| x < 5) {
                t.route.copy_from_slice(&r);
            }
            t.wide = v.get(3) == Some(&"1");
            t.rand_region = v.get(4) == Some(&"1");
        }
        Some(t)
    }
}

// ---- 14-bit pitch bend, the map area's curve, the project's transform sets

/// A 14-bit pitch bend value's range (Scale 14 Bit PitchBd).
pub const BEND_MIN: i64 = -8192;
pub const BEND_MAX: i64 = 8191;

/// A pitch bend event's 14-bit value (-8192..8191) from its bytes (Data Byte 1 the LSB, Data
/// Byte 2 the MSB, as regions keep them).
pub fn bend14(d1: u8, d2: u8) -> i64 {
    (((d2 as i64) << 7) | d1 as i64) - 8192
}

/// The bytes (LSB, MSB) of a 14-bit value, kept within -8192..8191.
pub fn bend14_split(v: i64) -> (u8, u8) {
    let raw = (v.clamp(BEND_MIN, BEND_MAX) + 8192) as u16;
    ((raw & 0x7F) as u8, (raw >> 7) as u8)
}

impl Transform {
    /// What the map area shows for a set that reshapes values with a fixed curve (Exponential
    /// Velocity, Velocity Limiter...): the column (Velocity, else Pitch) and the output for each
    /// input 0..127. None when no such operation is set (or the set works on 14-bit bend).
    pub fn curve(&self) -> Option<(usize, Vec<u8>)> {
        if self.wide {
            return None;
        }
        for p in [2usize, 1] {
            let op = self.op_for(p);
            if matches!(op, Op::Thru | Op::Rand(..) | Op::PlusMinusRand(_) | Op::Crescendo(..) | Op::RelCres(..) | Op::Reverse) {
                continue;
            }
            let mut rng = Rng(1);
            let out = (0..128i64).map(|v| eval(op, v, 0.0, (0.0, 0.0), (0, 127, 63.5), &self.map, &mut rng).clamp(0, 127) as u8).collect();
            return Some((p, out));
        }
        None
    }
}

/// How many entries at the top of the Presets menu are Logic's write-protected templates.
pub const PROTECTED: usize = PRESETS.len();

/// The project's transform sets (the 30 user slots, which the "using Transform User Preset"
/// key commands run). Saved with the project (Studio's project settings file).
#[derive(Clone, Debug, PartialEq)]
pub struct TransformBank {
    pub slots: Vec<Option<Transform>>,
}

impl Default for TransformBank {
    fn default() -> Self {
        TransformBank { slots: vec![None; 30] }
    }
}

impl TransformBank {
    /// The Presets menu: the write-protected templates, then the user sets (menu index, name).
    pub fn entries(&self) -> Vec<String> {
        PRESETS.iter().map(|p| p.to_string()).chain(self.slots.iter().flatten().map(|t| t.name.clone())).collect()
    }

    /// Whether a Presets menu entry is a write-protected template.
    pub fn is_protected(entry: usize) -> bool {
        entry < PROTECTED
    }

    /// Choosing a Presets entry: a fresh copy of the set (and its slot, for a user set). Any
    /// temporary changes made to the set that was open are not kept.
    pub fn choose(&self, entry: usize) -> Option<(Transform, Option<usize>)> {
        if entry < PROTECTED {
            return preset(PRESETS[entry]).map(|t| (t, None));
        }
        let slot = self.slots.iter().enumerate().filter(|(_, t)| t.is_some()).nth(entry - PROTECTED)?.0;
        self.slots[slot].clone().map(|t| (t, Some(slot)))
    }

    /// Saves the working set. A user set opened from `from` and still under `original` name is
    /// updated; a templates (write-protected) or a set given a new name is saved as a new
    /// set in the first free slot, and the original stays. Returns the slot.
    pub fn save(&mut self, working: &Transform, from: Option<usize>, original: &str) -> Option<usize> {
        if let Some(k) = from.filter(|&k| k < self.slots.len() && working.name == original && self.slots[k].is_some()) {
            self.slots[k] = Some(working.clone());
            return Some(k);
        }
        let mut t = working.clone();
        let taken = |n: &str, s: &TransformBank| PRESETS.contains(&n) || s.slots.iter().flatten().any(|x| x.name == n);
        let base = t.name.clone();
        let mut k = 2;
        while taken(&t.name, self) {
            t.name = format!("{base} {k}");
            k += 1;
        }
        let free = self.slots.iter().position(|s| s.is_none())?;
        self.slots[free] = Some(t);
        Some(free)
    }

    /// The sets as lines for the project's settings file ("tfset", slot, the set's line).
    pub fn to_lines(&self) -> String {
        self.slots.iter().enumerate().filter_map(|(k, t)| t.as_ref().map(|t| format!("tfset\t{}\t{}\n", k + 1, t.to_line()))).collect()
    }

    /// The sets of those lines (other lines are skipped); None when there are none.
    pub fn from_lines(text: &str) -> Option<TransformBank> {
        let mut b = TransformBank::default();
        let mut any = false;
        for l in text.lines() {
            let Some(rest) = l.strip_prefix("tfset\t") else { continue };
            let Some((slot, line)) = rest.split_once('\t') else { continue };
            if let (Ok(k), Some(t)) = (slot.parse::<usize>(), Transform::from_line(line)) {
                if (1..=b.slots.len()).contains(&k) {
                    b.slots[k - 1] = Some(t);
                    any = true;
                }
            }
        }
        any.then_some(b)
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn mapset_events_write_the_map_for_later_operations() {
        let ev = |kind, d1, d2| Ev { kind, pos: 0, ch: 0, d1, d2, len: 0 };
        let mut t = Transform::new("m");
        t.map_set = true;
        t.status = 0xB0;
        // the event (5, 90) sets map[5] = 90; Data Byte 1 then goes through the map: 5 becomes 90
        t.ops[1] = Op::UseMap;
        let mut v = vec![ev(0xB0, 5, 90)];
        t.apply_events(&mut v, &[], 0, &mut Rng(1));
        assert_eq!(v[0].d1, 90);
    }

    #[test]
    fn status_fix_exchange_delete() {
        let ev = |kind, pos, d1, d2, len| Ev { kind, pos, ch: 0, d1, d2, len };
        // Copy mode, Position Add 1, Status Fix Control, Pitch (Data Byte 1) Fix 1: a CC1 a tick
        // after each note, its value the velocity
        let mut t = Transform::new("t");
        t.mode = 3;
        t.status = 0x90;
        t.status_fix = 0xB0;
        t.ops[0] = Op::Add(1);
        t.ops[1] = Op::Fix(1);
        let mut v = vec![ev(0x90, 0, 60, 90, 480), ev(0xB0, 100, 7, 100, 0)];
        t.apply_events(&mut v, &[], 0, &mut Rng(1));
        assert!(v.contains(&ev(0xB0, 1, 1, 90, 0)));
        assert!(v.contains(&ev(0xB0, 481, 1, 0, 0)));
        assert_eq!(v[0].kind, 0x90);
        // Delete mode, Status Control, Data Byte 1 = 7: the volume events go
        let mut d = Transform::new("d");
        d.mode = 2;
        d.status = 0xB0;
        d.conds[1] = Cond::Equal(7);
        let mut v = vec![ev(0x90, 0, 7, 90, 480), ev(0xB0, 0, 7, 100, 0), ev(0xB0, 0, 10, 100, 0)];
        d.apply_events(&mut v, &[], 0, &mut Rng(1));
        assert_eq!(v.len(), 2);
        // Data Byte 1 and 2 exchanged (before the operations)
        let mut x = Transform::new("x");
        x.route = [0, 2, 1, 3, 4];
        x.ops[1] = Op::Add(1);
        let mut v = vec![ev(0xB0, 0, 7, 100, 0)];
        x.apply_events(&mut v, &[], 0, &mut Rng(1));
        assert_eq!((v[0].d1, v[0].d2), (101, 7));
        assert!(x.uses_status());
        let back = Transform::from_line(&x.to_line()).unwrap();
        assert_eq!(back.route, x.route);
        // notes to CC1 (Status Fix)
        let mut c = Transform::new("c");
        c.status_fix = 0xB0;
        c.ops[1] = Op::Fix(1);
        let mut v = vec![ev(0x90, 0, 60, 90, 480)];
        c.apply_events(&mut v, &[], 0, &mut Rng(1));
        assert_eq!(v[0], ev(0xB0, 0, 1, 90, 0));
    }

    use super::*;

    fn n(pos: u32, len: u32, pitch: u8, velocity: u8) -> Note {
        Note { channel: 0, pitch, velocity, pos, len, muted: false }
    }

    fn run(name: &str, notes: &mut Vec<Note>, sel: &[usize]) {
        let t = preset(name).unwrap();
        let o = origin_for(&t, notes, sel, 0);
        t.operate(notes, sel, o, &mut Rng(7));
    }

    #[test]
    fn modes_map_and_subposition() {
        let notes0 = vec![n(0, 240, 60, 100), n(960, 240, 62, 50), n(3840 + 960, 240, 60, 80)];
        // Delete selected events: the C3s go
        let mut t = Transform::new("x");
        t.conds[1] = Cond::Equal(60);
        t.mode = 2;
        let mut v = notes0.clone();
        t.apply(&mut v, &[], 0, &mut Rng(1));
        assert_eq!(v.len(), 1);
        // Apply and delete unselected: only the C3s stay, transposed
        t.mode = 1;
        t.ops[1] = Op::Add(12);
        let mut v = notes0.clone();
        t.apply(&mut v, &[], 0, &mut Rng(1));
        assert_eq!(v.iter().map(|x| x.pitch).collect::<Vec<_>>(), vec![72, 72]);
        // Copy, then apply: originals kept
        t.mode = 3;
        let mut v = notes0.clone();
        let sel = t.apply(&mut v, &[], 0, &mut Rng(1));
        assert_eq!((v.len(), sel.len()), (5, 2));
        // the map: 60 → 72 transposes C3 to C4
        let mut t = Transform::new("m");
        t.map[60] = 72;
        t.ops[1] = Op::UseMap;
        let mut v = notes0.clone();
        t.apply(&mut v, &[], 0, &mut Rng(1));
        assert_eq!(v.iter().map(|x| x.pitch).collect::<Vec<_>>(), vec![72, 62, 72]);
        // Map condition: values mapped first
        let mut t = Transform::new("c");
        t.map[62] = 10;
        t.conds[1] = Cond::Map(0, 20);
        assert_eq!(t.select(&notes0, 0), vec![1]);
        // Subposition: second beat of any bar
        let mut t = Transform::new("s");
        t.sub = Cond::Equal(960);
        assert_eq!(t.select(&notes0, 0), vec![1, 2]);
        // Smaller/Equal includes the value
        assert!(Cond::Smaller(5).test(5) && Cond::Greater(5).test(5));
        // Rel.Cres keeps differences
        let mut t = Transform::new("r");
        t.conds[0] = Cond::Inside(0, 960);
        t.ops[2] = Op::RelCres(60, 100);
        let mut v = vec![n(0, 10, 60, 70), n(960, 10, 60, 90)];
        t.apply(&mut v, &[], 0, &mut Rng(1));
        assert_eq!((v[0].velocity, v[1].velocity), (50, 110));
        // lines keep the new fields
        let mut t = Transform::new("line");
        t.mode = 3;
        t.map[5] = 9;
        t.sub = Cond::Inside(0, 480);
        t.absolute = true;
        assert_eq!(Transform::from_line(&t.to_line()), Some(t));
    }

    #[test]
    fn every_preset_exists_and_eighteen_are_protected() {
        assert_eq!(PRESETS.len(), 18);
        assert_eq!(PROTECTED, 18);
        for p in PRESETS {
            assert!(preset(p).is_some(), "{p}");
        }
        let b = TransformBank::default();
        assert_eq!(b.entries().len(), 18);
        assert!(TransformBank::is_protected(17) && !TransformBank::is_protected(18));
    }

    #[test]
    fn velocity_presets() {
        let mut v = vec![n(0, 10, 60, 20), n(480, 10, 62, 127), n(960, 10, 64, 60)];
        run("Fixed Velocity", &mut v, &[0, 2]);
        assert_eq!(v.iter().map(|x| x.velocity).collect::<Vec<_>>(), [100, 127, 100]);
        run("Velocity Limiter", &mut v, &[]);
        assert_eq!(v[1].velocity, 110);
        // (Crescendo needs Position Inside: its range is the ramp)
        let mut t = preset("Crescendo").unwrap();
        t.conds[0] = Cond::Inside(0, 960);
        t.operate(&mut v, &[], 0, &mut Rng(7));
        assert_eq!(v.iter().map(|x| x.velocity).collect::<Vec<_>>(), [40, 80, 120]);
        let mut v = vec![n(0, 10, 60, 64)];
        run("Exponential Velocity", &mut v, &[]);
        assert!(v[0].velocity < 64);
        let mut v = vec![n(0, 10, 60, 64); 50];
        run("Random Velocity", &mut v, &[]);
        assert!(v.iter().all(|x| (40..=127).contains(&x.velocity)));
        assert!(v.iter().any(|x| x.velocity != v[0].velocity));
    }

    #[test]
    fn speed_and_reverse() {
        let mut v = vec![n(960, 480, 60, 80), n(1920, 480, 62, 80)];
        run("Double Speed", &mut v, &[]);
        assert_eq!(v.iter().map(|x| (x.pos, x.len)).collect::<Vec<_>>(), [(960, 240), (1440, 240)]);
        run("Half Speed", &mut v, &[]);
        assert_eq!(v.iter().map(|x| (x.pos, x.len)).collect::<Vec<_>>(), [(960, 480), (1920, 480)]);
        let mut v = vec![n(0, 10, 60, 80), n(480, 10, 62, 80), n(1920, 10, 72, 80)];
        run("Reverse Position", &mut v, &[]);
        assert_eq!(v.iter().map(|x| x.pos).collect::<Vec<_>>(), [1920, 1440, 0]);
        // Reverse Pitch mirrors around the Flip note (60 in the preset)
        run("Reverse Pitch", &mut v, &[]);
        assert_eq!(v.iter().map(|x| x.pitch).collect::<Vec<_>>(), [60, 58, 48]);
        let mut t = preset("Reverse Pitch").unwrap();
        assert_eq!(t.ops[1], Op::Flip(60));
        t.ops[1] = Op::Flip(66);
        let mut v = vec![n(0, 10, 60, 80), n(0, 10, 70, 80)];
        t.operate(&mut v, &[], 0, &mut Rng(7));
        assert_eq!(v.iter().map(|x| x.pitch).collect::<Vec<_>>(), [72, 62]);
        let mut v = vec![n(0, 10, 60, 80), n(480, 10, 62, 80), n(1920, 10, 72, 80)];
        run("Transposition", &mut v, &[0]);
        assert_eq!(v[0].pitch, 72);
    }

    #[test]
    fn length_presets() {
        let mut v = vec![n(0, 100, 60, 80), n(0, 3000, 61, 80), n(0, 370, 62, 80)];
        run("Maximum Note Length", &mut v, &[]);
        assert_eq!(v[1].len, 960);
        run("Minimum Note Length", &mut v, &[]);
        assert_eq!(v[0].len, 240);
        run("Quantize Note Length", &mut v, &[]);
        assert_eq!(v[2].len, 480);
        run("Fixed Note Length", &mut v, &[]);
        assert!(v.iter().all(|x| x.len == 240));
    }

    #[test]
    fn humanize_stays_close() {
        let mut v: Vec<Note> = (0..40).map(|k| n(1000 + k * 240, 200, 60, 80)).collect();
        let before = v.clone();
        run("Humanize", &mut v, &[]);
        for (a, b) in before.iter().zip(&v) {
            assert!((a.pos as i64 - b.pos as i64).abs() <= 10);
            assert!((a.velocity as i64 - b.velocity as i64).abs() <= 10);
            assert!((a.len as i64 - b.len as i64).abs() <= 10);
        }
        assert_ne!(before, v);
    }

    #[test]
    fn conditions_select_and_operate() {
        let mut v = vec![n(0, 10, 60, 30), n(480, 10, 62, 90), n(960, 10, 64, 120)];
        let mut t = Transform::new("loud ones");
        t.conds[2] = Cond::Greater(80);
        t.ops[2] = Op::Sub(20);
        let sel = t.select_and_operate(&mut v, 0, &mut Rng(1));
        assert_eq!(sel, vec![1, 2]);
        assert_eq!(v.iter().map(|x| x.velocity).collect::<Vec<_>>(), [30, 70, 100]);
        t.conds[1] = Cond::Inside(61, 63);
        assert_eq!(t.select(&v, 0), Vec::<usize>::new(), "62 is now 70: not > 80");
        t.conds[2] = Cond::All;
        assert_eq!(t.select(&v, 0), vec![1]);
        // Operate Only: only the selected that match
        t.operate(&mut v, &[0, 1], 0, &mut Rng(1));
        assert_eq!(v[1].velocity, 50);
        assert_eq!(v[0].velocity, 30);
        assert!(Cond::Outside(10, 20).test(5) && !Cond::Outside(10, 20).test(15));
        assert_eq!(Op::Add(3).with_index(11), Op::Rand(3, 3));
        let mut o = Op::Thru.with_index(16);
        o.set_values(1, 127, 1.0);
        assert_eq!(o, Op::Crescendo(1, 127));
        assert_eq!(Op::QUp(240).with_index(14), Op::QUp(240));
    }

    #[test]
    fn user_preset_lines_round_trip() {
        let mut t = preset("Humanize").unwrap();
        t.name = "My Humanize".into();
        t.conds[1] = Cond::Inside(36, 60);
        t.ops[0] = Op::Scale(1.5, -3);
        assert_eq!(Transform::from_line(&t.to_line()), Some(t));
        assert_eq!(Transform::from_line("junk"), None);
    }

    #[test]
    fn random_pitch_stays_within_the_regions_notes() {
        let mut v = vec![n(0, 10, 50, 80), n(10, 10, 55, 80), n(20, 10, 64, 80)];
        v.extend((0..60).map(|k| n(30 + k, 10, 55, 80)));
        let t = preset("Random Pitch").unwrap();
        assert!(t.rand_region);
        let mut rng = Rng(5);
        t.operate(&mut v, &[], 0, &mut rng);
        assert!(v.iter().all(|x| (50..=64).contains(&x.pitch)), "{:?}", v.iter().map(|x| x.pitch).collect::<Vec<_>>());
        assert!(v.iter().any(|x| x.pitch != 55));
        // survives the user-set line
        assert!(Transform::from_line(&t.to_line()).unwrap().rand_region);
    }

    #[test]
    fn expon_negative_is_logarithmic_and_keeps_the_ends() {
        let ex = |f: f64, v: i64| eval(Op::Expo(f), v, 0.0, (0.0, 0.0), (0, 127, 0.0), &identity_map(), &mut Rng(1));
        for f in [-3.0, -1.0, 0.0, 1.0, 4.0] {
            assert_eq!((ex(f, 0), ex(f, 127)), (0, 127), "{f}");
        }
        assert!(ex(2.0, 64) < 64, "positive: exponential, below the diagonal");
        assert!(ex(-2.0, 64) > 64, "negative: logarithmic, above it");
        assert_eq!(ex(0.0, 64), 64);
        assert!(ex(-2.0, 32) > ex(-1.0, 32));
    }

    #[test]
    fn map_area_curve_for_velocity_presets() {
        let (p, c) = preset("Exponential Velocity").unwrap().curve().unwrap();
        assert_eq!((p, c.len(), c[0], c[127]), (2, 128, 0, 127));
        assert!(c[64] < 64);
        let (_, c) = preset("Velocity Limiter").unwrap().curve().unwrap();
        assert_eq!((c[50], c[110], c[120], c[127]), (50, 110, 110, 110));
        assert!(preset("Humanize").unwrap().curve().is_none());
        assert!(preset("Scale 14bit PitchBd").unwrap().curve().is_none());
    }

    #[test]
    fn velocity_limiter_caps_at_max() {
        let mut v = vec![n(0, 10, 60, 120), n(0, 10, 61, 20)];
        run("Velocity Limiter", &mut v, &[]);
        assert_eq!((v[0].velocity, v[1].velocity), (110, 20));
    }

    #[test]
    fn crescendo_only_works_with_position_inside() {
        let mut v = vec![n(0, 10, 60, 80), n(480, 10, 62, 80), n(960, 10, 64, 80)];
        let mut t = Transform::new("c");
        t.ops[2] = Op::Crescendo(40, 120);
        t.operate(&mut v, &[], 0, &mut Rng(1));
        assert!(v.iter().all(|x| x.velocity == 80), "Position All: no effect");
        t.conds[0] = Cond::Inside(0, 960);
        t.operate(&mut v, &[], 0, &mut Rng(1));
        assert_eq!(v.iter().map(|x| x.velocity).collect::<Vec<_>>(), [40, 80, 120]);
        // Rel.Cres likewise
        let mut r = Transform::new("r");
        r.ops[2] = Op::RelCres(10, 20);
        let mut w = vec![n(0, 10, 60, 80), n(960, 10, 62, 80)];
        r.operate(&mut w, &[], 0, &mut Rng(1));
        assert!(w.iter().all(|x| x.velocity == 80));
        r.conds[0] = Cond::Inside(0, 960);
        r.operate(&mut w, &[], 0, &mut Rng(1));
        assert_eq!((w[0].velocity, w[1].velocity), (10, 20));
        // Pitch Cresc. D0 to G6, Position Inside: same pitches go up
        let mut p = Transform::new("p");
        p.conds[0] = Cond::Inside(0, 960);
        p.ops[1] = Op::Crescendo(26, 103);
        let mut v = vec![n(0, 10, 60, 80), n(480, 10, 60, 80), n(960, 10, 60, 80)];
        p.operate(&mut v, &[], 0, &mut Rng(1));
        assert!(v[0].pitch < v[1].pitch && v[1].pitch < v[2].pitch);
    }

    fn bend(pos: u32, v: i64) -> Ev {
        let (d1, d2) = bend14_split(v);
        Ev { kind: 0xE0, pos, ch: 0, d1, d2, len: 0 }
    }

    #[test]
    fn scale_14_bit_pitch_bend() {
        assert_eq!((BEND_MIN, BEND_MAX), (-8192, 8191));
        assert_eq!((bend14(0, 0), bend14(127, 127)), (-8192, 8191));
        assert_eq!(bend14_split(99999), (127, 127));
        assert_eq!(bend14_split(-99999), (0, 0));
        let mut t = preset("Scale 14bit PitchBd").unwrap();
        assert_eq!((t.status, t.wide), (0xE0, true));
        // top field the factor, the lower the value added after
        t.ops[1] = Op::Scale(0.5, 100);
        let mut v = vec![bend(0, 4000), bend(10, -2000), bend(20, 0), Ev { kind: 0xB0, pos: 0, ch: 0, d1: 7, d2: 90, len: 0 }];
        t.apply_events(&mut v, &[], 0, &mut Rng(1));
        let got: Vec<i64> = v[..3].iter().map(|e| bend14(e.d1, e.d2)).collect();
        assert_eq!(got, [2100, -900, 100], "fine steps kept, not 7-bit");
        assert_eq!((v[3].d1, v[3].d2), (7, 90), "other events untouched");
        // clamped to the 14-bit range
        t.ops[1] = Op::Scale(4.0, 0);
        let mut v = vec![bend(0, 7000), bend(0, -7000)];
        t.apply_events(&mut v, &[], 0, &mut Rng(1));
        assert_eq!((bend14(v[0].d1, v[0].d2), bend14(v[1].d1, v[1].d2)), (8191, -8192));
        assert!(Transform::from_line(&t.to_line()).unwrap().wide);
    }

    #[test]
    fn sets_rename_keeps_original_and_changes_are_temporary() {
        let mut b = TransformBank::default();
        // a preset (write-protected) saved under its name becomes a user set with another name
        let (mut w, from) = b.choose(10).unwrap();
        assert_eq!((w.name.as_str(), from), ("Reverse Pitch", None));
        w.ops[1] = Op::Flip(48);
        let k = b.save(&w, from, "Reverse Pitch").unwrap();
        assert_eq!(b.slots[k].as_ref().unwrap().name, "Reverse Pitch 2");
        assert_eq!(preset("Reverse Pitch").unwrap().ops[1], Op::Flip(60), "template untouched");
        // a user set saved under its name updates it
        let (mut w, from) = b.choose(18).unwrap();
        assert_eq!(from, Some(k));
        w.ops[1] = Op::Flip(50);
        assert_eq!(b.save(&w, from, "Reverse Pitch 2"), Some(k));
        assert_eq!(b.entries().len(), 19);
        // temporary edits (not saved) are gone when another set is chosen and back
        let (mut w, _) = b.choose(18).unwrap();
        w.ops[1] = Op::Flip(1);
        let _ = b.choose(0);
        assert_eq!(b.choose(18).unwrap().0.ops[1], Op::Flip(50));
        // renaming creates a new identical set, the original stays
        let (mut w, from) = b.choose(18).unwrap();
        w.name = "Mirror".into();
        let k2 = b.save(&w, from, "Reverse Pitch 2").unwrap();
        assert_ne!(k2, k);
        assert_eq!(b.slots[k].as_ref().unwrap().name, "Reverse Pitch 2");
        let mut same = b.slots[k].clone().unwrap();
        same.name = "Mirror".into();
        assert_eq!(b.slots[k2], Some(same));
        assert_eq!(b.entries().len(), 20);
    }

    #[test]
    fn sets_are_saved_in_the_project_lines() {
        let mut b = TransformBank::default();
        let mut t = preset("Humanize").unwrap();
        t.name = "Mine".into();
        b.slots[3] = Some(t.clone());
        let text = format!("# comment\ninst\tT0\tx\n{}", b.to_lines());
        let back = TransformBank::from_lines(&text).unwrap();
        assert_eq!(back, b);
        assert!(TransformBank::from_lines("# nothing\n").is_none());
    }

    #[test]
    fn subposition_follows_time_signature_changes() {
        let mut t = Transform::new("x");
        t.bar = 3840;
        // 4/4 to bar 3, then 3/4 (2880 ticks) from tick 7680
        t.bars = vec![(0, 3840), (7680, 2880)];
        assert_eq!(t.sub_of(7680 + 2880 + 960, 0), 960);
        assert_eq!(t.sub_of(3840 + 960, 0), 960);
        t.bars.clear();
        assert_eq!(t.sub_of(7680 + 2880 + 960, 0), (7680 + 2880 + 960) % 3840);
    }
}
