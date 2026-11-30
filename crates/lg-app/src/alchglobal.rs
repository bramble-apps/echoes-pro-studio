//! Alchemy settings that belong to the user rather than to a preset, and the age of a preset:
//! the Quality menu and a ModWheel set to None are remembered between presets (and sessions),
//! and a preset saved before Arp Cycle Reset existed loads with it off.

use lg_synth::alchemy::{QUALITY, SNAP_WHEEL};

fn file() -> Option<std::path::PathBuf> {
    crate::pluginwin::settings_dir("Alchemy").map(|d| d.join("global.txt"))
}

/// What the user chose last: (Quality, ModWheel None).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Globals {
    pub quality: Option<f32>,
    pub wheel_none: bool,
}

pub fn parse(text: &str) -> Globals {
    let mut g = Globals::default();
    for l in text.lines() {
        match l.split_once('=') {
            Some(("quality", v)) => g.quality = v.trim().parse().ok(),
            Some(("wheel_none", v)) => g.wheel_none = v.trim() == "1",
            _ => {}
        }
    }
    g
}

pub fn render(g: &Globals) -> String {
    format!("quality={}\nwheel_none={}\n", g.quality.map(|q| q.to_string()).unwrap_or_default(), g.wheel_none as u8)
}

pub fn read() -> Globals {
    file().and_then(|f| std::fs::read_to_string(f).ok()).map(|t| parse(&t)).unwrap_or_default()
}

/// Notes the Quality / ModWheel edits among this frame's parameter changes.
pub fn remember(set: &[(u32, f32)]) {
    let mut g = None;
    for &(id, v) in set {
        if id == QUALITY || id == SNAP_WHEEL {
            let cur = g.get_or_insert_with(read);
            if id == QUALITY {
                cur.quality = Some(v.round());
            } else {
                cur.wheel_none = v.round() == 0.0;
            }
        }
    }
    if let (Some(g), Some(f)) = (g, file()) {
        if let Some(d) = f.parent() {
            let _ = std::fs::create_dir_all(d);
        }
        let _ = std::fs::write(f, render(&g));
    }
}

/// A preset's values as they should be applied: its Quality is the remembered one, ModWheel None
/// stays None, and a preset without Arp Cycle Reset (an older one) has it off.
pub fn adjust_with(pairs: &[(u32, f32)], g: &Globals) -> Vec<(u32, f32)> {
    let mut out = pairs.to_vec();
    let mut put = |id: u32, v: f32, only_missing: bool| {
        if let Some(e) = out.iter_mut().find(|e| e.0 == id) {
            if !only_missing {
                e.1 = v;
            }
        } else {
            out.push((id, v));
        }
    };
    put(lg_synth::alchemy_arp::CYCLE_RESET, 0.0, true);
    if let Some(q) = g.quality {
        put(QUALITY, q, false);
    }
    if g.wheel_none {
        put(SNAP_WHEEL, 0.0, false);
    }
    out
}

pub fn adjust(pairs: &[(u32, f32)]) -> Vec<(u32, f32)> {
    adjust_with(pairs, &read())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn globals_round_trip() {
        let g = Globals { quality: Some(2.0), wheel_none: true };
        assert_eq!(parse(&render(&g)), g);
        assert_eq!(parse(""), Globals::default());
    }

    #[test]
    fn presets_take_the_remembered_values_and_old_ones_lose_cycle_reset() {
        let g = Globals { quality: Some(2.0), wheel_none: true };
        let out = adjust_with(&[(QUALITY, 0.0), (SNAP_WHEEL, 7.0)], &g);
        let get = |id| out.iter().find(|e| e.0 == id).map(|e| e.1);
        assert_eq!(get(QUALITY), Some(2.0));
        assert_eq!(get(SNAP_WHEEL), Some(0.0));
        assert_eq!(get(lg_synth::alchemy_arp::CYCLE_RESET), Some(0.0), "an older preset: off");
        // a preset that has it keeps it; nothing remembered leaves the preset's own values
        let out = adjust_with(&[(lg_synth::alchemy_arp::CYCLE_RESET, 1.0), (QUALITY, 0.0)], &Globals::default());
        assert_eq!(out.iter().find(|e| e.0 == lg_synth::alchemy_arp::CYCLE_RESET).unwrap().1, 1.0);
        assert_eq!(out.iter().find(|e| e.0 == QUALITY).unwrap().1, 0.0);
    }
}
