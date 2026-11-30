//! Score velocity editing extras: the MIDI Data Display format of velocity values (Decimal or
//! Hexadecimal, kept in the project settings) and MIDI Out, which plays the note when its
//! velocity is changed (the inspector's Velocity value, the Velocity tool) so the change is heard.

use crate::app::App;
use crate::projsettings::Values;

const FORMAT_KEY: &str = "Score / MIDI Data Display";
const OUT_KEY: &str = "Score / MIDI Out";

/// The MIDI Data Display pop-up's choices.
pub const FORMATS: [&str; 2] = ["Decimal", "Hexadecimal"];

/// The chosen display format (0 Decimal, 1 Hexadecimal).
pub fn format_of(v: &Values) -> usize {
    v.0.get(FORMAT_KEY).and_then(|s| FORMATS.iter().position(|f| f == s)).unwrap_or(0)
}

pub fn set_format(app: &mut App, k: usize) {
    app.checkpoint("MIDI Data Display");
    app.proj.0.insert(FORMAT_KEY.into(), FORMATS[k.min(1)].into());
    app.after_edit();
}

/// A velocity (or other data value) as the MIDI Data Display format shows it.
pub fn shown(v: &Values, value: f32) -> String {
    let n = value.round().clamp(0.0, 255.0) as u32;
    if format_of(v) == 1 {
        format!("${n:02X}")
    } else {
        n.to_string()
    }
}

/// MIDI Out (on unless switched off).
pub fn midi_out(v: &Values) -> bool {
    v.0.get(OUT_KEY).is_none_or(|s| s != "0")
}

pub fn set_midi_out(app: &mut App, on: bool) {
    app.proj.0.insert(OUT_KEY.into(), if on { "1" } else { "0" }.into());
}

/// With MIDI Out on, plays the first of the notes (region `rix` of track `t`) at its velocity.
pub fn audition(app: &mut App, t: usize, rix: usize, notes: &[usize]) {
    if !midi_out(&app.proj) {
        return;
    }
    let Some(n) = notes.first().and_then(|&i| app.project.as_ref()?.tracks.get(t)?.regions.get(rix)?.notes.get(i).cloned()) else { return };
    crate::pianoroll::preview_vel(app, t, n.pitch, n.velocity);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn data_display_and_midi_out() {
        let mut v = Values::default();
        assert_eq!(shown(&v, 64.0), "64");
        assert!(midi_out(&v));
        v.0.insert(FORMAT_KEY.into(), "Hexadecimal".into());
        assert_eq!(shown(&v, 64.0), "$40");
        assert_eq!(format_of(&v), 1);
        v.0.insert(OUT_KEY.into(), "0".into());
        assert!(!midi_out(&v));
    }
}
