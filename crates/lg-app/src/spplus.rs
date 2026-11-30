//! Tracks area: Session Player regions as Logic's. With Settings ▸ View ▸ Tracks ▸ Show “+”
//! button next to Session Player regions (on by default), a “+” shows on hover right of a
//! track's Session Player region where the track is free (after its last one, and in the gaps
//! between regions); a click adds a Session Player region there, filling the gap (eight bars
//! after the last one). Session Player regions always move and resize in No Overlap drag mode.

use egui::{pos2, vec2, Color32, Rect, Sense, Stroke};
use lg_core::regions::DragMode;

use crate::app::App;
use crate::look;

pub const COMMANDS: &[&str] = &[];

pub const SHOW_PLUS: &str = "View / Tracks / Show “+” button next to Session Player regions";

/// Whether region `r` of track `t` is a Session Player region (Bass, Keyboard or Synth Player,
/// or a Drummer region).
pub fn is_player_region(app: &App, t: usize, r: usize) -> bool {
    app.players.contains_key(&(t, r)) || app.project.as_ref().and_then(|p| p.tracks.get(t)).is_some_and(|tr| tr.kind == lg_core::TrackKind::Drummer && r < tr.regions.len())
}

/// The drag mode a move or resize of region `r` uses: No Overlap for Session Player regions,
/// else the Tracks area's.
pub fn drag_mode(app: &App, t: usize, r: usize, mode: DragMode) -> DragMode {
    if is_player_region(app, t, r) {
        DragMode::NoOverlap
    } else {
        mode
    }
}

/// Where the “+” buttons go on a track: (start, length) of the region each would add, right of
/// every Session Player region (`regions`: start, length, is a player region) that is followed
/// by free space: up to the next region, or `tail` ticks after the last.
pub fn plus_spots(regions: &[(u32, u32, bool)], tail: u32) -> Vec<(u32, u32)> {
    let mut out = Vec::new();
    for &(s, l, player) in regions {
        if !player {
            continue;
        }
        let end = s + l;
        // (inside another region: no space there)
        if regions.iter().any(|&(s2, l2, _)| s2 < end && s2 + l2 > end) {
            continue;
        }
        let next = regions.iter().map(|&(s2, _, _)| s2).filter(|&s2| s2 >= end).min();
        match next {
            Some(n) if n > end => out.push((end, n - end)),
            Some(_) => {}
            None => out.push((end, tail)),
        }
    }
    out.sort();
    out.dedup();
    out
}

/// The one “+” of an empty Session Player track: at the project start, adding `tail` ticks.
pub fn empty_track_spot(tail: u32) -> Vec<(u32, u32)> {
    vec![(0, tail)]
}

/// Draws and handles the “+” buttons on track `t`'s lane (hover shows them).
pub fn lane(app: &mut App, ui: &egui::Ui, t: usize, lane: Rect, x_of: &dyn Fn(f32) -> f32) {
    if !app.logic_settings.on(SHOW_PLUS) {
        return;
    }
    let Some(tr) = app.project.as_ref().and_then(|p| p.tracks.get(t)) else { return };
    if tr.kind != lg_core::TrackKind::Instrument {
        return;
    }
    let regions: Vec<(u32, u32, bool)> = tr.regions.iter().enumerate().map(|(ri, r)| (r.start, r.length, app.players.contains_key(&(t, ri)))).collect();
    // (an empty Session Player track — its default region type Session Player, no regions
    // left: the “+” at the project start)
    let empty_player_track = tr.regions.is_empty() && tr.extra.set.default_region == lg_core::trackmix::RegionType::SessionPlayer;
    if !regions.iter().any(|r| r.2) && !empty_player_track {
        return;
    }
    let hover = ui.input(|i| i.pointer.hover_pos()).is_some_and(|h| lane.contains(h));
    if !hover {
        return;
    }
    let p = ui.painter_at(lane);
    let spots = if empty_player_track { empty_track_spot(8 * app.bar_ticks()) } else { plus_spots(&regions, 8 * app.bar_ticks()) };
    for (start, len) in spots {
        let x = x_of(start as f32);
        let br = Rect::from_center_size(pos2(x + 13.0, lane.center().y), vec2(18.0, 18.0));
        if !lane.intersects(br) {
            continue;
        }
        let resp = ui.interact(br, ui.scope_id().with(("sp-plus", t, start)), Sense::click()).on_hover_text("Add a Session Player region");
        let fill = if resp.hovered() { look::accent() } else { Color32::from_black_alpha(110) };
        p.circle_filled(br.center(), 9.0, fill);
        p.circle_stroke(br.center(), 9.0, Stroke::new(1.0, Color32::from_white_alpha(140)));
        crate::glyphs::paint(&p, br, crate::glyphs::ph::PLUS, 12.0, Color32::WHITE);
        if resp.clicked() {
            app.checkpoint("Create Session Player Region");
            if let Some(r) = crate::spx::new_region(app, t, start, len, None) {
                app.selected_region = Some((t, r));
                app.selected_track = Some(t);
                app.dirty = true;
                app.load_engine();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plus_after_the_last_and_in_gaps() {
        // player 0..100, gap, player 200..300, a plain region 300..400
        let regions = [(0, 100, true), (200, 100, true), (300, 100, false)];
        assert_eq!(plus_spots(&regions, 800), vec![(100, 100)]);
        // the last region is a player one: a spot of `tail` after it
        let regions = [(0, 100, true), (100, 50, true)];
        assert_eq!(plus_spots(&regions, 800), vec![(150, 800)]);
        // no player regions: none
        assert!(plus_spots(&[(0, 100, false)], 800).is_empty());
        // an empty Session Player track: one at the project start
        assert_eq!(empty_track_spot(800), vec![(0, 800)]);
    }
}
