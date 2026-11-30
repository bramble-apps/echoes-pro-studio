//! Alchemy's typed names, kept in the plug-in's settings as hidden parameters (one per
//! character): the Perform controls' names (slots 0–15: eight knobs, four XY axes, four envelope
//! knobs; an empty name means the automatic one) and the Transform pad's eight snapshot names
//! (slots 16–23, shown on the pad, searched by the Browser and passed to Smart Controls).

use lg_dsp::{Param, Unit};

pub const NAMES: u32 = 71000;
pub const SLOTS: usize = 24;
pub const LEN: usize = 16;
pub const SNAP_SLOT: usize = 16;

pub fn id(slot: usize, ch: usize) -> u32 {
    NAMES + (slot * LEN + ch) as u32
}

pub fn params() -> Vec<Param> {
    let mut v = Vec::with_capacity(SLOTS * LEN);
    for s in 0..SLOTS {
        let n: &'static str = Box::leak(format!("Name {}", s + 1).into_boxed_str());
        for c in 0..LEN {
            v.push(Param::new(id(s, c), n, 0.0, 255.0, 0.0, Unit::None).hide());
        }
    }
    v
}

/// The name in a slot ("" when empty).
pub fn read(get: &dyn Fn(u32) -> f32, slot: usize) -> String {
    let mut s = String::new();
    for c in 0..LEN {
        let x = get(id(slot, c)).round() as u32;
        if x == 0 {
            break;
        }
        s.push(char::from_u32(x).unwrap_or('?'));
    }
    s
}

/// The parameter values that store `name` (cut to 16 Latin-1 characters; no control characters).
pub fn encode(slot: usize, name: &str) -> Vec<(u32, f32)> {
    let chars: Vec<u32> = name.chars().filter(|c| !c.is_control()).map(|c| if (c as u32) < 256 { c as u32 } else { b'?' as u32 }).take(LEN).collect();
    (0..LEN).map(|c| (id(slot, c), chars.get(c).copied().unwrap_or(0) as f32)).collect()
}

/// The shown name of Transform pad snapshot k: its own, or "Snapshot k".
pub fn snapshot_name(get: &dyn Fn(u32) -> f32, k: usize) -> String {
    let n = read(get, SNAP_SLOT + k);
    if n.is_empty() { format!("Snapshot {}", k + 1) } else { n }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn round_trip() {
        let e = encode(17, "Bold Pluck");
        let m: std::collections::HashMap<u32, f32> = e.into_iter().collect();
        assert_eq!(read(&|i| m.get(&i).copied().unwrap_or(0.0), 17), "Bold Pluck");
        assert_eq!(snapshot_name(&|_| 0.0, 2), "Snapshot 3");
        let long = encode(0, "A very long name indeed");
        assert_eq!(long.len(), LEN);
    }
}
