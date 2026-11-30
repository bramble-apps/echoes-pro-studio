//! The Piano Roll's Automation/MIDI area: a strip under the MIDI Draw lanes that shows the edited
//! track's automation (the same curves as the Tracks area's automation lane: edits show in both
//! at once), with the Automation (track / region) button, the parameter pop-up, and Cycle Through,
//! which steps through the automation curves the track has. Shown with the A button in the
//! area's corner (Show/Hide Automation).

use std::sync::atomic::{AtomicBool, Ordering};

use egui::{pos2, vec2, Rect, Sense};

use crate::app::App;
use crate::glyphs::{self, ph};
use crate::look;

pub const COMMANDS: &[&str] = &[];

static SHOWN: AtomicBool = AtomicBool::new(false);

/// Height of the strip: the header row and the lane.
const HEADER_H: f32 = 22.0;
const LANE_H: f32 = 84.0;

pub fn shown() -> bool {
    SHOWN.load(Ordering::Relaxed)
}

pub fn toggle() {
    SHOWN.fetch_xor(true, Ordering::Relaxed);
}

/// The strip's height (0 while hidden).
pub fn height() -> f32 {
    if shown() {
        HEADER_H + LANE_H
    } else {
        0.0
    }
}

/// The curves (keys) of track `t` that have points, in the project's order.
pub fn curves(app: &App, t: usize) -> Vec<crate::automation::Key> {
    app.project.as_ref().and_then(|p| p.tracks.get(t)).map(|tr| tr.automation.iter().filter(|l| !l.points.is_empty()).map(crate::automation::Key::of).collect()).unwrap_or_default()
}

/// The controllers the selected region of track `t` holds, as MIDI automation keys.
pub fn midi_data(app: &App, t: usize) -> Vec<crate::automation::Key> {
    let Some((tt, r)) = app.selected_region.filter(|x| x.0 == t) else { return Vec::new() };
    let Some(rg) = app.project.as_ref().and_then(|p| p.tracks.get(tt)?.regions.get(r)) else { return Vec::new() };
    let mut ccs: Vec<u8> = rg.ext.events.iter().filter(|e| e.kind == 0xB0).map(|e| e.number).collect();
    ccs.sort_unstable();
    ccs.dedup();
    ccs.into_iter().map(|cc| crate::automation::Key::plugin(crate::automation::MIDI_SLOT, cc as u32)).collect()
}

/// The key after `cur` in `all` (wrapping); the first when `cur` is not there; None for none.
pub fn next_key<K: PartialEq + Copy>(all: &[K], cur: K) -> Option<K> {
    if all.is_empty() {
        return None;
    }
    match all.iter().position(|k| *k == cur) {
        Some(i) => Some(all[(i + 1) % all.len()]),
        None => Some(all[0]),
    }
}

/// Cycle Through: the next existing automation curve of the track.
pub fn cycle(app: &mut App, t: usize) {
    let mut all = curves(app, t);
    // (and the MIDI data the edited region holds: its controllers)
    for k in midi_data(app, t) {
        if !all.contains(&k) {
            all.push(k);
        }
    }
    let cur = crate::automation::shown(app, t);
    if let Some(k) = next_key(&all, cur) {
        crate::automation::show_key(app, t, k);
    } else {
        app.tell("This track has no automation curves");
    }
}

/// The corner button that shows the strip while it is hidden.
pub fn corner_button(ui: &mut egui::Ui, at: Rect) {
    if shown() {
        return;
    }
    let r = Rect::from_min_size(pos2(at.min.x + 3.0, at.max.y - 21.0), vec2(20.0, 18.0));
    let resp = ui.interact(r, ui.id().with("rollauto-show"), Sense::click()).on_hover_text("Show Automation");
    ui.painter().rect_filled(r, 4.0, if resp.hovered() { look::button_on() } else { look::group_bg() });
    glyphs::paint(ui.painter(), r, ph::LINE_SEGMENTS, 12.0, look::text());
    if resp.clicked() {
        toggle();
    }
}

/// Draws the strip in `area` (its full width; `left` is the grid's left edge) for track `t`.
pub fn draw(app: &mut App, ui: &mut egui::Ui, area: Rect, left: f32, t: usize, x_of: &dyn Fn(f32) -> f32, tick_of: &dyn Fn(f32) -> f32) {
    if !shown() {
        return;
    }
    let p = ui.painter_at(area);
    p.rect_filled(area, 0.0, look::pane_bg());
    p.hline(area.x_range(), area.min.y, egui::Stroke::new(1.0, look::line()));
    let head = Rect::from_min_size(area.min, vec2(area.width(), HEADER_H));
    // hide, Cycle Through and the header (Automation button, mode, parameter) in the left part
    let hide = Rect::from_min_size(pos2(head.min.x + 3.0, head.min.y + 2.0), vec2(20.0, HEADER_H - 4.0));
    if ui.interact(hide, ui.id().with("rollauto-hide"), Sense::click()).on_hover_text("Hide Automation").clicked() {
        toggle();
    }
    p.rect_filled(hide, 4.0, look::button_on());
    glyphs::paint(&p, hide, ph::LINE_SEGMENTS, 12.0, look::text());
    let cyc = Rect::from_min_size(pos2(hide.max.x + 3.0, hide.min.y), vec2(20.0, hide.height()));
    let cr = ui.interact(cyc, ui.id().with("rollauto-cycle"), Sense::click()).on_hover_text("Cycle Through automation curves");
    p.rect_filled(cyc, 4.0, if cr.hovered() { look::button_on() } else { look::group_bg() });
    glyphs::paint(&p, cyc, ph::ARROWS_CLOCKWISE, 12.0, look::text());
    if cr.clicked() {
        cycle(app, t);
    }
    let hr = Rect::from_min_max(pos2(cyc.max.x + 4.0, head.min.y + 2.0), pos2(head.max.x - 4.0, head.max.y - 2.0));
    crate::automation::header(app, ui, hr, t);
    let lane = Rect::from_min_max(pos2(left, head.max.y), area.max);
    // (this strip's Snap Automation is the Piano Roll's own)
    crate::autoext::in_roll(true);
    crate::automation::lane(app, ui, lane, t, x_of, tick_of);
    crate::autoext::in_roll(false);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cycle_wraps() {
        assert_eq!(next_key(&[1, 2, 3], 1), Some(2));
        assert_eq!(next_key(&[1, 2, 3], 3), Some(1));
        assert_eq!(next_key(&[1, 2, 3], 9), Some(1));
        assert_eq!(next_key::<i32>(&[], 1), None);
    }
}
