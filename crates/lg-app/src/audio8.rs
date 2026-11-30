//! Audio editing, part 8: the Audio Track Editor's lower-half Marquee, Snap Edits to Zero
//! Crossings in its Snap pop-up and on splits, and Remove Silence from the Project Audio
//! Browser's region shortcut menu.

use lg_audio::AudioFile;

use crate::app::App;

/// Logic commands handled here.
pub const COMMANDS: &[&str] = &["Remove Silence…"];

/// In the Audio Track Editor's region, the lower half of the waveform is the Marquee: the Pointer
/// tool there selects material; the upper half moves the region.  `y` and `mid` are the pointer's
/// and the waveform's centre.
pub fn pointer_is_marquee(y: f32, mid: f32) -> bool {
    y > mid
}

/// A file frame moved to the nearest zero crossing when Snap Edits to Zero Crossings is on.
pub fn snap_frame(audio: Option<&AudioFile>, on: bool, frame: usize) -> usize {
    match (on, audio) {
        (true, Some(a)) => lg_audio::ops::zero_crossing(a, frame, 240),
        _ => frame,
    }
}

/// Remove Silence from a region of the Project Audio Browser: the region (when it is placed in
/// the Tracks area) is selected and the Remove Silence sheet opens.  False for an unplaced one.
pub fn remove_silence_from_browser(app: &mut App, placed: Option<(usize, usize)>) -> bool {
    let Some((t, r)) = placed else { return false };
    if app.project.as_ref().and_then(|p| p.tracks.get(t)?.regions.get(r)).is_none_or(|g| g.audio.is_none()) {
        return false;
    }
    app.selected_track = Some(t);
    app.selected_region = Some((t, r));
    app.selected_regions = vec![(t, r)];
    let ctx = app.ctx.clone();
    crate::b28c::set_silence_from_browser(true);
    crate::flex::command(app, &ctx, "Remove Silence…")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lower_half_is_the_marquee() {
        assert!(pointer_is_marquee(120.0, 100.0));
        assert!(!pointer_is_marquee(80.0, 100.0));
    }

    #[test]
    fn zero_crossing_snap_follows_the_setting() {
        let s = AudioFile::new(48_000, 1, (0..200).map(|i| (i as f32 * std::f32::consts::PI / 20.0).sin()).collect());
        let off = snap_frame(Some(&s), false, 23);
        assert_eq!(off, 23);
        let on = snap_frame(Some(&s), true, 23);
        assert!(on == 20 || on == 21, "{on}");
        assert_eq!(snap_frame(None, true, 23), 23);
    }

    #[test]
    fn remove_silence_opens_from_the_browser_for_placed_audio_regions() {
        let mut app = crate::tm::test_app();
        assert!(!remove_silence_from_browser(&mut app, None));
        let found = app.project.as_ref().unwrap().tracks.iter().enumerate().find_map(|(t, tr)| tr.regions.iter().position(|g| g.audio.is_some()).map(|r| (t, r)));
        if let Some((t, r)) = found {
            assert!(remove_silence_from_browser(&mut app, Some((t, r))));
            assert!(app.flex.silence_open);
            assert_eq!(app.selected_regions, vec![(t, r)]);
        }
        // a MIDI region does not take it
        let midi = app.project.as_ref().unwrap().tracks.iter().enumerate().find_map(|(t, tr)| tr.regions.iter().position(|g| g.audio.is_none()).map(|r| (t, r)));
        if let Some(m) = midi {
            assert!(!remove_silence_from_browser(&mut app, Some(m)));
        }
    }
}
