//! Several selected regions Shift-dragged to the empty space below the Live Loops grid: a new
//! track per item, each with its cell in the scene dropped on (arranged vertically). Pressing
//! Shift again before dropping switches to one new track holding them side by side
//! (horizontally: successive scenes from the one dropped on); each further press switches back.

use crate::app::App;

/// The Shift presses during a region drag (0: none; odd: vertical, even: horizontal). Reset
/// when no drag is going on.
pub fn shift_presses(ui: &egui::Ui, dragging: bool) -> u32 {
    let id = egui::Id::unique("ll-multi-shift");
    let shift = ui.input(|i| i.modifiers.shift);
    let (prev, n) = ui.data(|d| d.get_temp::<(bool, u32)>(id)).unwrap_or((false, 0));
    if !dragging {
        ui.data_mut(|d| d.remove::<(bool, u32)>(id));
        return 0;
    }
    let n = if shift && !prev { n + 1 } else { n };
    ui.data_mut(|d| d.insert_temp(id, (shift, n)));
    n
}

/// How the items land: None (only the dragged region, as a plain drag), vertical (a track
/// each) or horizontal (one track).
pub fn arrangement(presses: u32, items: usize) -> Option<bool> {
    (presses > 0 && items > 1).then_some(presses % 2 == 0)
}

/// The items a drag of region (t, r) carries: the selection when it holds it, else that one.
pub fn items(app: &App, t: usize, r: usize) -> Vec<(usize, usize)> {
    let sel = app.region_selection();
    if sel.contains(&(t, r)) {
        sel
    } else {
        vec![(t, r)]
    }
}

/// The items dropped below the grid on scene `sc`. One undo step.
pub fn below_grid(app: &mut App, items: &[(usize, usize)], sc: usize, horizontal: bool) -> bool {
    let Some(&(t0, _)) = items.first() else { return false };
    crate::cellinsp::checkpoint(app, "Copy to Cell");
    if horizontal {
        let Some(n) = crate::recording::new_track_like(app, t0) else { return false };
        let mut k = 0;
        for &(t, r) in items {
            if crate::liveloops::fits(app, t, r, n) {
                crate::liveloops::region_to_cell(app, t, r, (n, sc + k));
                k += 1;
            }
        }
    } else {
        for &(t, r) in items {
            if let Some(n) = crate::recording::new_track_like(app, t) {
                crate::liveloops::region_to_cell(app, t, r, (n, sc));
            }
        }
    }
    app.after_edit();
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shift_once_vertical_twice_horizontal() {
        assert_eq!(arrangement(0, 3), None);
        assert_eq!(arrangement(1, 3), Some(false));
        assert_eq!(arrangement(2, 3), Some(true));
        assert_eq!(arrangement(3, 3), Some(false));
        assert_eq!(arrangement(1, 1), None);
    }

    #[test]
    fn items_land_a_track_each_or_on_one_track() {
        let mut app = crate::tm::test_app();
        let n0 = app.project.as_ref().unwrap().tracks.len();
        let midi = app.project.as_ref().unwrap().tracks.iter().position(|t| t.kind == lg_core::TrackKind::Instrument).unwrap();
        let rg = lg_core::Region { name: "m".into(), start: 0, length: 1920, notes: Vec::new(), audio: None, muted: false, source: None, origin: None, props: Default::default(), ext: Default::default() };
        let tr = &mut app.project.as_mut().unwrap().tracks[midi];
        tr.regions = vec![rg.clone(), lg_core::Region { start: 1920, ..rg }];
        app.after_edit();
        let items = [(midi, 0), (midi, 1)];
        assert!(below_grid(&mut app, &items, 0, false));
        assert_eq!(app.project.as_ref().unwrap().tracks.len(), n0 + 2);
        assert!(app.live_loops.cells.contains_key(&(n0, 0)) && app.live_loops.cells.contains_key(&(n0 + 1, 0)));
        assert!(below_grid(&mut app, &items, 0, true));
        assert_eq!(app.project.as_ref().unwrap().tracks.len(), n0 + 3);
        assert!(app.live_loops.cells.contains_key(&(n0 + 2, 0)) && app.live_loops.cells.contains_key(&(n0 + 2, 1)));
    }

    #[test]
    fn recording_settings_for_selected_cells_of_one_type() {
        let mut app = crate::tm::test_app();
        app.live_loops.rec_mode = "Merge".into();
        let midi = app.project.as_ref().unwrap().tracks.iter().position(|t| t.kind == lg_core::TrackKind::Instrument).unwrap();
        let audio = app.project.as_ref().unwrap().tracks.iter().position(|t| t.kind == lg_core::TrackKind::Audio);
        let mut cells = vec![(midi, 0), (midi, 1)];
        cells.extend(audio.map(|a| (a, 0)));
        crate::liveloops::set_rec(&mut app, &cells, Some((midi, 0)), 0, "Takes");
        assert_eq!(crate::liveloops::rec_of(&app.live_loops, (midi, 1)).0, "Takes");
        // other cells (another type, or not selected) keep the defaults
        if let Some(a) = audio {
            assert_eq!(crate::liveloops::rec_of(&app.live_loops, (a, 0)).0, "Merge");
        }
        assert_eq!(crate::liveloops::rec_of(&app.live_loops, (midi, 5)).0, "Merge");
    }
}
