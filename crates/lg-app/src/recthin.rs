//! Project Settings ▸ Recording ▸ MIDI data reduction: controller, pressure and pitch bend
//! events recorded in quick succession are thinned (one per 1/64 note per series), always
//! keeping each run's final value, so the recorded curve ends where the controller stopped.

use lg_core::events::Control;

pub const KEY: &str = "Recording / MIDI / MIDI data reduction";

/// Ticks between kept events of one series (a 1/64 note).
pub const MIN_GAP: u32 = lg_core::events::PPQ / 16;

/// The events with MIDI data reduction applied (notes are not in here; program changes and
/// other kinds pass untouched).
pub fn thin(mut ccs: Vec<Control>) -> Vec<Control> {
    ccs.sort_by_key(|c| c.pos);
    let series = |c: &Control| -> Option<(u8, u8, u8)> {
        match c.kind & 0xF0 {
            0xB0 => Some((0xB0, c.channel, c.number)),
            0xD0 | 0xE0 | 0xA0 => Some((c.kind & 0xF0, c.channel, if c.kind & 0xF0 == 0xA0 { c.number } else { 0 })),
            // (Flashback's controllers are kept as 0xB)
            0x00 if c.kind == 0xB => Some((0xB0, c.channel, c.number)),
            _ => None,
        }
    };
    let n = ccs.len();
    let mut keep = vec![true; n];
    let mut last_kept: std::collections::HashMap<(u8, u8, u8), u32> = Default::default();
    for i in 0..n {
        let Some(s) = series(&ccs[i]) else { continue };
        let next = (i + 1..n).find(|&j| series(&ccs[j]) == Some(s));
        // the end of a run: kept whatever its spacing
        let run_end = next.is_none_or(|j| ccs[j].pos - ccs[i].pos > MIN_GAP * 4);
        match last_kept.get(&s) {
            Some(&at) if ccs[i].pos - at < MIN_GAP && !run_end => keep[i] = false,
            _ => {
                last_kept.insert(s, ccs[i].pos);
            }
        }
    }
    ccs.into_iter().zip(keep).filter(|(_, k)| *k).map(|(c, _)| c).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn data_reduction_keeps_the_final_value() {
        let cc = |pos, value| Control { kind: 0xB0, channel: 0, pos, number: 1, value };
        // a sweep, one event every 5 ticks, 0..=100
        let sweep: Vec<Control> = (0..=20).map(|k| cc(k * 5, (k * 5) as u8)).collect();
        let out = thin(sweep);
        assert!(out.len() < 21 && out.len() >= 2);
        assert_eq!(out.last().unwrap().value, 100);
        assert_eq!(out[0].value, 0);
        // another series is thinned on its own; a program change passes
        let mut mixed = vec![cc(0, 1), cc(2, 2), Control { kind: 0xE0, channel: 0, pos: 1, number: 0, value: 64 }, Control { kind: 0xC0, channel: 0, pos: 3, number: 5, value: 0 }];
        mixed.push(cc(4, 3));
        let out = thin(mixed);
        assert_eq!(out.iter().filter(|c| c.kind == 0xB0).last().unwrap().value, 3);
        assert!(out.iter().any(|c| c.kind == 0xE0) && out.iter().any(|c| c.kind == 0xC0));
    }
}
