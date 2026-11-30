//! Control surface device settings sent to the device (Logic's Logic Control / Mackie
//! Control device parameters: Transport button click, Backlight Saver Timeout, Touchless
//! moveable faders, Fader Touch Sensitivity; the Serial No. from its reply) and the Recording
//! Light device (a MIDI-controlled light for record-ready and recording).

use std::collections::BTreeMap;

/// The Recording Light's MIDI Status choices (their status nibbles).
pub const LIGHT_STATUS: [(&str, u8); 3] = [("Note On", 0x90), ("Control Change", 0xB0), ("Poly Pressure", 0xA0)];

/// A Recording Light's settings: MIDI Status (index into `LIGHT_STATUS`), MIDI Channel
/// (0–15), Data 1 for Any Record Ready LED, Data 1 for Recording, Data 2 On Value.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Light {
    pub status: u8,
    pub channel: u8,
    pub ready: u8,
    pub recording: u8,
    pub on: u8,
}

impl Default for Light {
    fn default() -> Light {
        Light { status: 0, channel: 0, ready: 1, recording: 0, on: 127 }
    }
}

impl Light {
    pub fn to_text(&self) -> String {
        format!("{} {} {} {} {}", self.status, self.channel, self.ready, self.recording, self.on)
    }
    pub fn from_text(t: &str) -> Light {
        let v: Vec<u8> = t.split_whitespace().filter_map(|x| x.parse().ok()).collect();
        if v.len() < 5 {
            return Light::default();
        }
        Light { status: v[0].min(2), channel: v[1].min(15), ready: v[2].min(127), recording: v[3].min(127), on: v[4].min(127) }
    }
}

/// The messages that bring the light up to date (`cache` remembers what was sent): the Any
/// Record Ready note while a track is record-enabled, the Recording note while recording.
pub fn light_msgs(l: &Light, ready: bool, recording: bool, cache: &mut BTreeMap<u8, u8>) -> Vec<[u8; 3]> {
    let status = LIGHT_STATUS[l.status.min(2) as usize].1 | (l.channel & 15);
    let mut out = Vec::new();
    for (key, d1, on) in [(250u8, l.ready, ready), (251u8, l.recording, recording)] {
        let v = if on { l.on } else { 0 };
        if cache.get(&key) != Some(&v) {
            cache.insert(key, v);
            out.push([status, d1 & 127, v]);
        }
    }
    out
}

/// A Mackie Control (0x14) or extender (0x15) SysEx message.
fn sysex(ext: bool, body: &[u8]) -> Vec<u8> {
    let mut m = vec![0xF0, 0x00, 0x00, 0x66, if ext { 0x15 } else { 0x14 }];
    m.extend_from_slice(body);
    m.push(0xF7);
    m
}

/// The device settings as Mackie Control SysEx: Transport button click (0x0A), LCD Backlight
/// Saver timeout in minutes (0x0B), Touchless movable faders (0x0C) and each fader's touch
/// sensitivity (0x0E: fader, 0–5).
pub fn mackie_config(ext: bool, click: bool, backlight_min: i32, touchless: bool, touch_sens: i32) -> Vec<Vec<u8>> {
    let mut v = vec![sysex(ext, &[0x0A, click as u8]), sysex(ext, &[0x0B, backlight_min.clamp(0, 127) as u8]), sysex(ext, &[0x0C, touchless as u8])];
    for f in 0..if ext { 8 } else { 9 } {
        v.push(sysex(ext, &[0x0E, f, touch_sens.clamp(0, 5) as u8]));
    }
    v
}

/// The serial number in a Mackie Control host connection query reply (0x01: seven ASCII
/// bytes of serial, then the challenge).
pub fn serial_of(bytes: &[u8]) -> Option<String> {
    if bytes.len() >= 13 && bytes[..4] == [0xF0, 0x00, 0x00, 0x66] && matches!(bytes[4], 0x14 | 0x15) && bytes[5] == 0x01 {
        let s: String = bytes[6..13].iter().map(|&b| b as char).filter(|c| !c.is_control()).collect();
        return Some(s.trim().to_string());
    }
    None
}

/// Touchless moveable faders: the fader counts as touched while its moves come in (and a
/// moment after), so the motor doesn't fight the hand.
pub fn touch_held(last_move: Option<std::time::Instant>) -> bool {
    last_move.is_some_and(|t| t.elapsed() < std::time::Duration::from_millis(400))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recording_light() {
        let l = Light { status: 0, channel: 2, ready: 10, recording: 11, on: 127 };
        let mut c = BTreeMap::new();
        assert_eq!(light_msgs(&l, true, false, &mut c), vec![[0x92, 10, 127], [0x92, 11, 0]]);
        // (nothing new: nothing sent)
        assert!(light_msgs(&l, true, false, &mut c).is_empty());
        assert_eq!(light_msgs(&l, true, true, &mut c), vec![[0x92, 11, 127]]);
        assert_eq!(Light::from_text(&l.to_text()), l);
        let cc = Light { status: 1, ..l };
        assert_eq!(light_msgs(&cc, false, false, &mut BTreeMap::new())[0], [0xB2, 10, 0]);
    }

    #[test]
    fn mackie_settings_and_serial() {
        let m = mackie_config(false, true, 15, false, 3);
        assert_eq!(m[0], vec![0xF0, 0, 0, 0x66, 0x14, 0x0A, 1, 0xF7]);
        assert_eq!(m[1][6], 15);
        assert_eq!(m.len(), 3 + 9);
        assert_eq!(*m.last().unwrap(), vec![0xF0, 0, 0, 0x66, 0x14, 0x0E, 8, 3, 0xF7]);
        let reply = [0xF0, 0, 0, 0x66, 0x14, 0x01, b'L', b'C', b'1', b'2', b'3', b'4', b'5', 1, 2, 3, 4, 0xF7];
        assert_eq!(serial_of(&reply).as_deref(), Some("LC12345"));
        assert!(!touch_held(None));
        assert!(touch_held(Some(std::time::Instant::now())));
    }
}
