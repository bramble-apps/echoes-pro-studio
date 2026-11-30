//! The Environment's GM Mixer: controller names, the 16 GM sound families, the GS / XG variation
//! banks, the bank-select + program-change message sequence and the GS / XG effect messages.

use crate::environment::{gsxg_effect, GM_PROGRAMS, GS_CHORUSES, GS_REVERBS, XG_CHORUSES, XG_REVERBS};

/// The 16 General MIDI sound families (8 programs each).
pub const FAMILIES: [&str; 16] = [
    "Piano", "Chromatic Percussion", "Organ", "Guitar", "Bass", "Strings", "Ensemble", "Brass", "Reed", "Pipe", "Synth Lead", "Synth Pad", "Synth Effects", "Ethnic", "Percussive", "Sound Effects",
];

/// The program numbers (0-based) of family `f`.
pub fn family_programs(f: usize) -> std::ops::Range<usize> {
    let f = f.min(15);
    f * 8..f * 8 + 8
}

/// A GM program's name.
pub fn program_name(prg: i32) -> &'static str {
    GM_PROGRAMS[prg.clamp(0, 127) as usize]
}

/// A standard controller's name with its number ("7 Volume"); just the number when it has none.
pub fn cc_name(n: i32) -> String {
    match cc_label(n) {
        Some(l) => format!("{n} {l}"),
        None => format!("{n}"),
    }
}

/// The controller's name without the number, kept short for the legend.
pub fn cc_short(n: i32) -> String {
    match cc_label(n) {
        Some(l) => l.chars().take(5).collect(),
        None => format!("{n}"),
    }
}

fn cc_label(n: i32) -> Option<&'static str> {
    Some(match n {
        0 => "Bank MSB",
        1 => "Mod Wheel",
        2 => "Breath",
        4 => "Foot",
        5 => "Port. Time",
        6 => "Data Entry",
        7 => "Volume",
        8 => "Balance",
        10 => "Pan",
        11 => "Expression",
        12 => "Effect 1",
        13 => "Effect 2",
        32 => "Bank LSB",
        38 => "Data LSB",
        64 => "Sustain",
        65 => "Portamento",
        66 => "Sostenuto",
        67 => "Soft Pedal",
        68 => "Legato",
        69 => "Hold 2",
        70 => "Variation",
        71 => "Resonance",
        72 => "Release",
        73 => "Attack",
        74 => "Brightness",
        75 => "Decay",
        76 => "Vib. Rate",
        77 => "Vib. Depth",
        78 => "Vib. Delay",
        91 => "Reverb",
        92 => "Tremolo",
        93 => "Chorus",
        94 => "Celeste",
        95 => "Phaser",
        98 => "NRPN LSB",
        99 => "NRPN MSB",
        100 => "RPN LSB",
        101 => "RPN MSB",
        120 => "All Sound Off",
        121 => "Reset Controllers",
        123 => "All Notes Off",
        _ => return None,
    })
}

/// Well-known GS variation tones (program, bank = CC 0 value, name).
const GS_VARS: &[(u8, u8, &str)] = &[
    (0, 8, "Piano 1w"), (0, 16, "European Pf"), (2, 8, "Piano 3w"), (4, 8, "Detuned EP 1"), (5, 8, "Detuned EP 2"),
    (16, 8, "Detuned Or.1"), (19, 8, "Church Org.2"), (24, 8, "Ukulele"), (24, 16, "Nylon Gt.o"), (25, 8, "12-str.Gt"),
    (25, 16, "Mandolin"), (26, 8, "Hawaiian Gt."), (27, 8, "Chorus Gt."), (30, 8, "Feedback Gt."), (38, 8, "Acid Bass"),
    (48, 8, "Orchestra"), (50, 8, "High Strings"), (56, 8, "Trumpet 2"), (60, 8, "French Horn 2"), (61, 8, "Brass 2"),
    (80, 8, "Sine Wave"), (81, 8, "Doctor Solo"), (98, 8, "Synth Mallet"),
];

/// Well-known XG variation voices (program, bank = Bank Select LSB, name).
const XG_VARS: &[(u8, u8, &str)] = &[
    (0, 1, "Grand Piano K"), (0, 18, "Mellow Grand Piano"), (0, 40, "Piano + Strings"), (0, 41, "Dream"),
    (4, 8, "Detuned EP 1"), (4, 16, "60's E.Piano"), (5, 8, "Detuned EP 2"), (24, 16, "Nylon Guitar 2"),
    (25, 16, "12 String Guitar"), (25, 35, "12 String Guitar 2"), (25, 96, "Mandolin"), (38, 18, "Resonance SH Bass"),
    (48, 3, "Slow Strings"), (50, 8, "Synth Strings 3"), (80, 6, "Sine Wave"), (81, 6, "Doctor Solo"),
];

fn table(std: i32) -> &'static [(u8, u8, &'static str)] {
    match std {
        1 => GS_VARS,
        2 => XG_VARS,
        _ => &[],
    }
}

/// The name shown for a program in a bank: the GM sound in bank 0, a known variation name, or
/// "Var. N". (Plain GM has no variations: its banks show as "Bank N".)
pub fn variation_name(std: i32, prg: i32, bank: i32) -> String {
    let (prg, bank) = (prg.clamp(0, 127), bank.clamp(0, 127));
    if bank == 0 {
        return program_name(prg).to_string();
    }
    if std == 0 {
        return format!("Bank {bank}");
    }
    table(std).iter().find(|(p, b, _)| *p as i32 == prg && *b as i32 == bank).map_or_else(|| format!("Var. {bank}"), |(_, _, n)| n.to_string())
}

/// The banks the Bank pop-up offers first for a program: bank 0 and the known variations.
pub fn variations(std: i32, prg: i32) -> Vec<(i32, String)> {
    let mut v = vec![(0, program_name(prg).to_string())];
    v.extend(table(std).iter().filter(|(p, _, _)| *p as i32 == prg).map(|(_, b, n)| (*b as i32, n.to_string())));
    v
}

/// A bank number as the Bank Select (MSB, LSB) pair: GM and GS carry it in the MSB (the GS
/// variation tone), XG in the LSB (MSB 0 = normal voices).
pub fn bank_select(std: i32, bank: i32) -> (u8, u8) {
    let b = bank.clamp(0, 127) as u8;
    if std == 2 { (0, b) } else { (b, 0) }
}

/// The messages that select a sound: Bank Select MSB (CC 0), LSB (CC 32), then the Program
/// Change, as (status type, data 1, data 2). Plain GM at bank 0 sends only the Program Change
/// unless `force_bank` (a bank change).
pub fn program_msgs(std: i32, bank: i32, prg: i32, force_bank: bool) -> Vec<(u8, u8, u8)> {
    let mut v = Vec::new();
    if force_bank || std != 0 || bank != 0 {
        let (msb, lsb) = bank_select(std, bank);
        v.push((0xB0, 0, msb));
        v.push((0xB0, 32, lsb));
    }
    v.push((0xC0, prg.clamp(0, 127) as u8, 0));
    v
}

fn gs_sum(body: &[u8]) -> u8 {
    ((128 - body.iter().map(|b| *b as u32).sum::<u32>() % 128) % 128) as u8
}

fn gs_set(addr: [u8; 3], data: &[u8]) -> Vec<u8> {
    let mut body = addr.to_vec();
    body.extend_from_slice(data);
    let mut m = vec![0xF0, 0x41, 0x10, 0x42, 0x12];
    m.extend_from_slice(&body);
    m.push(gs_sum(&body));
    m.push(0xF7);
    m
}

/// XG (reverb, chorus) type: the (MSB, LSB) of the effect type for the n-th entry of
/// XG_REVERBS / XG_CHORUSES.
fn xg_type(chorus: bool, k: usize) -> (u8, u8) {
    const REV: [(u8, u8); 12] = [(0, 0), (1, 0), (1, 1), (2, 0), (2, 1), (2, 2), (3, 0), (3, 1), (4, 0), (0x10, 0), (0x11, 0), (0x13, 0)];
    const CHO: [(u8, u8); 8] = [(0, 0), (0x41, 0), (0x41, 1), (0x41, 2), (0x42, 0), (0x42, 1), (0x43, 0), (0x43, 1)];
    if chorus { CHO[k.min(7)] } else { REV[k.min(11)] }
}

/// The GS / XG effect message. `what`: 0 Reverb Type (index into GS_REVERBS / XG_REVERBS),
/// 1 Chorus Type, 2 Reverb Level, 3 Chorus Level, 4 Reverb Time; None for plain GM.
pub fn effect_msg(std: i32, what: u8, v: u8) -> Option<Vec<u8>> {
    match (std, what) {
        (1, 0) => Some(gs_set([0x40, 0x01, 0x30], &[v.min(GS_REVERBS.len() as u8 - 1)])),
        (1, 1) => Some(gs_set([0x40, 0x01, 0x38], &[v.min(GS_CHORUSES.len() as u8 - 1)])),
        (2, 0 | 1) => {
            let chorus = what == 1;
            let n = if chorus { XG_CHORUSES.len() } else { XG_REVERBS.len() };
            let (msb, lsb) = xg_type(chorus, (v as usize).min(n - 1));
            Some(vec![0xF0, 0x43, 0x10, 0x4C, 0x02, 0x01, if chorus { 0x20 } else { 0x00 }, msb, lsb, 0xF7])
        }
        _ => gsxg_effect(std, what, v),
    }
}

/// Master Volume: Universal Device Control for GM, the GS address 40 00 04, the XG address 00 00 04.
pub fn master_volume(std: i32, v: u8) -> Vec<u8> {
    let v = v & 127;
    match std {
        1 => gs_set([0x40, 0x00, 0x04], &[v]),
        2 => vec![0xF0, 0x43, 0x10, 0x4C, 0x00, 0x00, 0x04, v, 0xF7],
        _ => vec![0xF0, 0x7F, 0x7F, 0x04, 0x01, 0x00, v, 0xF7],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn controller_names() {
        assert_eq!(cc_name(1), "1 Mod Wheel");
        assert_eq!(cc_name(2), "2 Breath");
        assert_eq!(cc_name(7), "7 Volume");
        assert_eq!(cc_name(10), "10 Pan");
        assert_eq!(cc_name(11), "11 Expression");
        assert_eq!(cc_name(91), "91 Reverb");
        assert_eq!(cc_name(93), "93 Chorus");
        assert_eq!(cc_name(3), "3");
        assert_eq!(cc_short(10), "Pan");
        assert_eq!(cc_short(11), "Expre");
    }

    #[test]
    fn families_cover_all_programs() {
        assert_eq!(FAMILIES.len() * 8, 128);
        assert_eq!(family_programs(0), 0..8);
        assert_eq!(family_programs(15), 120..128);
        assert_eq!(program_name(0), "Acoustic Grand Piano");
        assert_eq!(program_name(127), "Gunshot");
    }

    #[test]
    fn bank_and_program_sequence() {
        // GS: the variation in the MSB, then LSB 0, then the Program Change
        assert_eq!(program_msgs(1, 8, 4, true), vec![(0xB0, 0, 8), (0xB0, 32, 0), (0xC0, 4, 0)]);
        // XG: MSB 0, the variation in the LSB
        assert_eq!(program_msgs(2, 16, 4, true), vec![(0xB0, 0, 0), (0xB0, 32, 16), (0xC0, 4, 0)]);
        // plain GM at bank 0: only the Program Change; a bank change always sends all three
        assert_eq!(program_msgs(0, 0, 9, false), vec![(0xC0, 9, 0)]);
        assert_eq!(program_msgs(0, 0, 9, true).len(), 3);
        assert_eq!(program_msgs(1, 0, 9, false).len(), 3);
    }

    #[test]
    fn variation_lookup() {
        assert_eq!(variation_name(1, 0, 0), "Acoustic Grand Piano");
        assert_eq!(variation_name(1, 0, 8), "Piano 1w");
        assert_eq!(variation_name(2, 0, 1), "Grand Piano K");
        assert_eq!(variation_name(1, 0, 99), "Var. 99");
        assert_eq!(variation_name(2, 100, 5), "Var. 5");
        assert_eq!(variation_name(0, 0, 3), "Bank 3");
        let v = variations(1, 0);
        assert_eq!(v[0], (0, "Acoustic Grand Piano".to_string()));
        assert_eq!(v.len(), 3);
        assert_eq!(variations(0, 0).len(), 1);
    }

    #[test]
    fn gs_xg_effect_messages() {
        // GS reverb macro Hall 1 (3): 40 01 30 03, checksum 0x0C
        assert_eq!(effect_msg(1, 0, 3), Some(vec![0xF0, 0x41, 0x10, 0x42, 0x12, 0x40, 0x01, 0x30, 0x03, 0x0C, 0xF7]));
        // GS chorus macro Flanger (5): 40 01 38 05, checksum 0x02
        assert_eq!(effect_msg(1, 1, 5), Some(vec![0xF0, 0x41, 0x10, 0x42, 0x12, 0x40, 0x01, 0x38, 0x05, 0x02, 0xF7]));
        // XG reverb Hall 2 = 01/01, chorus Celeste 2 = 42/01
        assert_eq!(effect_msg(2, 0, 2), Some(vec![0xF0, 0x43, 0x10, 0x4C, 0x02, 0x01, 0x00, 0x01, 0x01, 0xF7]));
        assert_eq!(effect_msg(2, 1, 5), Some(vec![0xF0, 0x43, 0x10, 0x4C, 0x02, 0x01, 0x20, 0x42, 0x01, 0xF7]));
        assert_eq!(effect_msg(0, 0, 1), None);
        // master volume
        assert_eq!(master_volume(1, 100), vec![0xF0, 0x41, 0x10, 0x42, 0x12, 0x40, 0x00, 0x04, 100, 0x58, 0xF7]);
        assert_eq!(master_volume(2, 100), vec![0xF0, 0x43, 0x10, 0x4C, 0x00, 0x00, 0x04, 100, 0xF7]);
        assert_eq!(master_volume(0, 100), vec![0xF0, 0x7F, 0x7F, 0x04, 0x01, 0x00, 100, 0xF7]);
    }
}
