//! Opening and closing take folders as Logic does it from a folder's disclosure triangle:
//! a click opens or closes that folder; Option-click on a selected folder opens (or closes)
//! every selected take folder; with all the regions of the track selected, a click opens (or
//! closes) all the take folders on that track.
//! Also the Quick Swipe Comping button in an audio take folder's upper-left corner.

use crate::app::App;

/// The folders a disclosure click on folder `fi` opens or closes.
pub fn disclosure_targets(app: &App, fi: usize, alt: bool) -> Vec<usize> {
    let Some(p) = app.project.as_ref() else { return vec![fi] };
    let Some(f) = p.takes.get(fi) else { return vec![fi] };
    let sel = app.region_selection();
    let selected_folders: Vec<usize> = {
        let mut v: Vec<usize> = sel.iter().filter_map(|&(t, r)| crate::takes::folder_index(app, t, r)).collect();
        v.sort_unstable();
        v.dedup();
        v
    };
    if alt && selected_folders.contains(&fi) {
        return selected_folders;
    }
    // (every region on the folder's track selected: all its take folders)
    let n = p.tracks.get(f.track).map_or(0, |t| t.regions.len());
    if n > 0 && (0..n).all(|r| sel.contains(&(f.track, r))) {
        return (0..p.takes.len()).filter(|&k| p.takes[k].track == f.track).collect();
    }
    vec![fi]
}

/// A click on folder `fi`'s disclosure triangle (`alt`: Option held).
pub fn disclose(app: &mut App, fi: usize, alt: bool) {
    let Some(open) = app.project.as_ref().and_then(|p| p.takes.get(fi)).map(|f| !f.expanded) else { return };
    for k in disclosure_targets(app, fi, alt) {
        if let Some(f) = app.project.as_mut().and_then(|p| p.takes.get_mut(k)) {
            f.expanded = open;
        }
    }
    app.rec.takes.focus = Some(fi);
}

/// The Quick Swipe Comping button right of the triangle (audio folders only: Quick Swipe
/// Comping doesn't work on MIDI takes). Returns the width it took.
pub fn qsc_button(app: &mut App, ui: &mut egui::Ui, p: &egui::Painter, at: egui::Pos2, fi: usize, midi: bool) -> f32 {
    if midi {
        return 0.0;
    }
    let r = egui::Rect::from_min_size(at, egui::vec2(14.0, 12.0));
    let on = app.rec.takes.quick_swipe;
    p.rect_filled(r, 3.0, if on { egui::Color32::from_rgb(0xf0, 0xb0, 0x30) } else { egui::Color32::from_gray(0x50) });
    crate::glyphs::paint(p, r, crate::glyphs::ph::HAND_SWIPE_RIGHT, 10.0, if on { egui::Color32::BLACK } else { egui::Color32::WHITE });
    let resp = ui.interact(r, ui.scope_id().with(("take-qsc", fi)), egui::Sense::click()).on_hover_text("Quick Swipe Comping (Alt+Q)");
    if resp.clicked() {
        app.rec.takes.quick_swipe = !on;
    }
    r.width() + 2.0
}

#[cfg(test)]
mod tests {
    use super::*;
    use lg_core::takes::TakeFolder;

    fn app_with_folders() -> App {
        let mut app = crate::tm::test_app();
        let p = app.project.as_mut().unwrap();
        p.tracks.truncate(0);
        p.tracks.push(lg_core::Track::new("Inst", lg_core::TrackKind::Instrument));
        p.tracks.push(lg_core::Track::new("Inst 2", lg_core::TrackKind::Instrument));
        let note = |pos: u32| lg_core::events::Note { channel: 0, pitch: 60, velocity: 90, pos, len: 100, muted: false };
        let reg = |s: u32| lg_core::Region { name: String::new(), start: s, length: 960, notes: vec![note(s)], audio: None, muted: false, source: None, origin: None, props: Default::default(), ext: Default::default() };
        p.takes.push(TakeFolder::new(0, "A", reg(0)));
        p.takes.push(TakeFolder::new(0, "B", reg(3840)));
        p.takes.push(TakeFolder::new(1, "C", reg(0)));
        for fi in 0..3 {
            crate::takes::sync(&mut app, fi);
        }
        app
    }

    #[test]
    fn a_click_opens_one_and_alt_opens_the_selected() {
        let mut app = app_with_folders();
        disclose(&mut app, 0, false);
        let open: Vec<bool> = app.project.as_ref().unwrap().takes.iter().map(|f| f.expanded).collect();
        assert_eq!(open, vec![true, false, false]);
        // select folder 0 (track 0) and folder 2 (track 1): Option-click opens both
        disclose(&mut app, 0, false);
        let r0 = app.project.as_ref().unwrap().tracks[0].regions.iter().position(|r| r.start == 0).unwrap();
        let r2 = app.project.as_ref().unwrap().tracks[1].regions.iter().position(|r| r.start == 0).unwrap();
        app.select_regions(vec![(0, r0), (1, r2)]);
        assert_eq!(disclosure_targets(&app, 0, true), vec![0, 2]);
        // (not selected: just the one)
        assert_eq!(disclosure_targets(&app, 1, true), vec![1]);
        // all of track 0's regions selected: a click opens its folders
        let n = app.project.as_ref().unwrap().tracks[0].regions.len();
        app.select_regions((0..n).map(|r| (0, r)).collect());
        disclose(&mut app, 1, false);
        let open: Vec<bool> = app.project.as_ref().unwrap().takes.iter().map(|f| f.expanded).collect();
        assert_eq!(open, vec![true, true, false]);
    }
}
