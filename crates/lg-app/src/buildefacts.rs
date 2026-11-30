//! Small Tracks-area behaviours (Logic facts, batch E): Shift-click on a track name with the
//! control bar's Solo on, the track meter's clip LED, the record target among tracks on one
//! channel strip, renaming from the Track inspector, record-enable groups with the same input,
//! the Flex tool's pointer and the x on a flex marker, the alternatives pop-up's Show Inactive.

use crate::app::App;
use eframe::egui::{self, pos2, Color32, CursorIcon, Painter, Rect, Sense, Stroke};

/// Logic command names this file implements (none new: the behaviours hang on existing gestures).
pub const COMMANDS: &[&str] = &[];

/// Shift-click on track names with the control bar's Solo active: the tracks selected by the
/// click are soloed (the others keep their state).
pub fn solo_selected_tracks(app: &mut App) -> bool {
    if !app.solo_mode || app.ta.selected.is_empty() {
        return false;
    }
    app.checkpoint("Solo Tracks");
    let sel = app.ta.selected.clone();
    if let Some(p) = app.project.as_mut() {
        for t in sel {
            if let Some(tr) = p.tracks.get_mut(t) {
                tr.solo = true;
            }
        }
    }
    app.after_edit();
    true
}

/// The clip LED's state: once the level has reached full scale it stays lit until it is clicked.
pub fn latch_clip(lit: bool, level: f32) -> bool {
    lit || level >= 1.0
}

/// The overload LED at the right end of a track's volume meter: lights red at an overload and
/// stays until clicked.
#[allow(dead_code)]
pub fn clip_led(app: &App, ui: &mut egui::Ui, hp: &Painter, groove: Rect, i: usize) {
    let lv = app.engine.lock().map(|e| e.meters.get(i).copied().unwrap_or(0.0)).unwrap_or(0.0);
    let id = ui.scope_id().with(("clip-led", i));
    let was: bool = ui.data(|d| d.get_temp(id)).unwrap_or(false);
    let lit = latch_clip(was, lv);
    let c = pos2(groove.max.x + 3.0, groove.center().y - 6.0);
    let r = Rect::from_center_size(c, egui::vec2(8.0, 8.0));
    let resp = ui.interact(r, id.with("hit"), Sense::click()).on_hover_text("Clip indicator (click: reset)");
    let on = lit && !resp.clicked();
    hp.circle_filled(c, 2.5, if on { Color32::from_rgb(0xff, 0x30, 0x30) } else { Color32::from_gray(0x3a) });
    if on != was {
        ui.data_mut(|d| d.insert_temp(id, on));
    }
}

/// Of the tracks to record onto, one per shared channel strip: the focused one when it is among
/// them, else the uppermost.
pub fn one_per_strip(app: &App, v: Vec<usize>, focused: Option<usize>) -> Vec<usize> {
    let mut out: Vec<usize> = Vec::new();
    for &t in &v {
        let owner = crate::tm::strip_owner(app, t);
        let same: Vec<usize> = v.iter().copied().filter(|&o| crate::tm::strip_owner(app, o) == owner).collect();
        let pick = focused.filter(|f| same.contains(f)).or_else(|| same.iter().copied().min()).unwrap_or(t);
        if t == pick && !out.contains(&t) {
            out.push(t);
        }
    }
    out
}

/// Renames track `t` (Return in the Track inspector's name field). False: unchanged.
pub fn rename_track(app: &mut App, t: usize, name: &str) -> bool {
    let name = name.trim();
    if name.is_empty() || app.project.as_ref().and_then(|p| p.tracks.get(t)).is_none_or(|tr| tr.name == name) {
        return false;
    }
    app.checkpoint("Rename Track");
    if let Some(tr) = app.project.as_mut().and_then(|p| p.tracks.get_mut(t)) {
        tr.name = name.to_string();
    }
    app.after_edit();
    true
}

/// The strips record-enabled along with `s` by a group linking Record Enable: only those with
/// an input different from `s`'s and from each other's.
pub fn arm_members(app: &App, s: usize) -> Vec<usize> {
    let input = |x: usize| app.mix.inputs.get(&x).copied().unwrap_or_default();
    let members: Vec<(usize, crate::mixstate::Input)> = crate::mixstate::linked(app, s, crate::mixstate::L_RECORD).into_iter().filter(|&o| o != s).map(|o| (o, input(o))).collect();
    arm_filter(input(s), &members)
}

/// Which of `members` (with their inputs) arm along with a strip on input `own`.
pub fn arm_filter<I: PartialEq + Copy>(own: I, members: &[(usize, I)]) -> Vec<usize> {
    let mut seen = vec![own];
    let mut out = Vec::new();
    for &(o, i) in members {
        if !seen.contains(&i) {
            seen.push(i);
            out.push(o);
        }
    }
    out
}

/// The Flex tool's pointer: over a transient marker it grabs it, elsewhere it makes one.
pub fn flex_tool_cursor(over_marker: bool) -> CursorIcon {
    if over_marker {
        CursorIcon::ResizeHorizontal
    } else {
        CursorIcon::Crosshair
    }
}

/// The x in the region header over a flex marker: the marker's x position when `pos` is on it.
pub fn marker_x_button(hits: &[(f32, usize, Option<usize>)], header_cy: f32, pos: egui::Pos2) -> Option<f32> {
    hits.iter().filter(|h| h.2.is_some()).map(|h| h.0).find(|&px| (px - pos.x).abs() <= 6.0 && (header_cy - pos.y).abs() <= 6.0)
}

/// Draws the x over the flex marker under the pointer in the region header.
pub fn paint_marker_x(p: &Painter, hits: &[(f32, usize, Option<usize>)], header: Rect, hover: egui::Pos2) {
    if let Some(px) = hits.iter().filter(|h| h.2.is_some()).map(|h| h.0).find(|&px| (px - hover.x).abs() <= 6.0) {
        let c = pos2(px, header.center().y);
        p.circle_filled(c, 6.0, Color32::from_black_alpha(170));
        let s = Stroke::new(1.5, Color32::WHITE);
        p.line_segment([c + egui::vec2(-2.5, -2.5), c + egui::vec2(2.5, 2.5)], s);
        p.line_segment([c + egui::vec2(-2.5, 2.5), c + egui::vec2(2.5, -2.5)], s);
    }
}

/// The inactive alternatives the pop-up lists below the active one (Show Inactive ticked).
pub fn listed_alternatives(show_inactive: bool, names: &[String]) -> Vec<String> {
    if show_inactive {
        names.to_vec()
    } else {
        Vec::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shift_click_solos_the_selected_tracks_with_solo_mode() {
        let mut app = crate::tm::test_app();
        app.ta.selected = vec![0, 1];
        app.solo_mode = false;
        assert!(!solo_selected_tracks(&mut app));
        app.solo_mode = true;
        assert!(solo_selected_tracks(&mut app));
        let p = app.project.as_ref().unwrap();
        assert!(p.tracks[0].solo && p.tracks[1].solo);
    }

    #[test]
    fn clip_led_latches() {
        assert!(!latch_clip(false, 0.5));
        assert!(latch_clip(false, 1.0));
        assert!(latch_clip(true, 0.1));
    }

    #[test]
    fn strip_sharing_tracks_record_to_focused_else_uppermost() {
        let mut app = crate::tm::test_app();
        {
            let p = app.project.as_mut().unwrap();
            p.tracks[0].extra.id = 100;
            p.tracks[1].extra.id = 101;
            p.tracks[1].extra.set.same_strip = Some(100);
            p.tracks[2].extra.id = 102;
            p.tracks[2].extra.set.same_strip = Some(100);
        }
        assert_eq!(one_per_strip(&app, vec![1, 2], None), vec![1]);
        assert_eq!(one_per_strip(&app, vec![1, 2], Some(2)), vec![2]);
        assert_eq!(one_per_strip(&app, vec![0, 3], Some(2)), vec![0, 3]);
    }

    #[test]
    fn inspector_rename_changes_the_track() {
        let mut app = crate::tm::test_app();
        assert!(rename_track(&mut app, 0, "  Lead  "));
        assert_eq!(app.project.as_ref().unwrap().tracks[0].name, "Lead");
        assert!(!rename_track(&mut app, 0, "Lead"));
        assert!(!rename_track(&mut app, 0, "  "));
    }

    #[test]
    fn flex_tool_cursor_and_marker_x() {
        assert_ne!(flex_tool_cursor(true), flex_tool_cursor(false));
        let hits = vec![(50.0, 10, None), (80.0, 20, Some(0))];
        assert_eq!(marker_x_button(&hits, 10.0, pos2(82.0, 12.0)), Some(80.0));
        assert_eq!(marker_x_button(&hits, 10.0, pos2(50.0, 10.0)), None);
        assert_eq!(marker_x_button(&hits, 10.0, pos2(80.0, 30.0)), None);
    }

    #[test]
    fn show_inactive_lists_the_alternatives() {
        let n = vec!["A".to_string(), "B".to_string()];
        assert_eq!(listed_alternatives(true, &n), n);
        assert!(listed_alternatives(false, &n).is_empty());
    }

    #[test]
    fn grouped_strips_arm_together_only_with_different_inputs() {
        // own input 0; members 1 (input 0: skipped), 2 (input 1), 3 (input 1: skipped), 4 (input 2)
        assert_eq!(arm_filter(0, &[(1, 0), (2, 1), (3, 1), (4, 2)]), vec![2, 4]);
        let app = crate::tm::test_app();
        assert!(arm_members(&app, 0).is_empty());
    }
}
