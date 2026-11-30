//! The Tracks area's View menu toggles Studio keeps here (Logic Pro 13): Grid Lines (the bar
//! lines in the lanes, on by default) and Secondary Ruler (a second ruler under the main one in
//! the other time format: minutes and seconds under bars and beats, bars under a time ruler).

use std::sync::atomic::{AtomicBool, Ordering};

use crate::app::App;

pub const COMMANDS: &[&str] = &["Grid Lines", "Secondary Ruler", "Show/Hide Colors"];

static GRID_LINES: AtomicBool = AtomicBool::new(true);
static SECONDARY: AtomicBool = AtomicBool::new(false);

/// The secondary ruler's height (points).
pub const SECONDARY_H: f32 = 16.0;

pub fn secondary_ruler() -> bool {
    SECONDARY.load(Ordering::Relaxed)
}

/// Draws the secondary ruler over ticks `t0..t1`: time labels under a musical ruler, bar numbers
/// under a time one.
pub fn secondary(app: &App, p: &egui::Painter, r: egui::Rect, x_of: &dyn Fn(f32) -> f32, t0: f32, t1: f32, px_per_tick: f32, musical: bool) {
    use egui::{pos2, Align2, Stroke};
    p.rect_filled(r, 0.0, crate::look::ta_ruler());
    p.hline(r.x_range(), r.max.y - 0.5, Stroke::new(1.0, crate::look::ta_seam()));
    let col = crate::look::text_dim();
    if musical {
        // (Display Time As a SMPTE format: time code, with the project's start time)
        let labels = if crate::timeruler::smpte_shown(app) { crate::timeruler::smpte_labels(app, t0 as f64, t1 as f64, px_per_tick as f64) } else { crate::timeruler::labels(app, t0 as f64, t1 as f64, px_per_tick as f64) };
        for (t, text) in labels {
            let x = x_of(t as f32);
            p.vline(x, r.min.y + 3.0..=r.max.y, Stroke::new(1.0, crate::look::ta_ruler_tick()));
            p.text(pos2(x + 3.0, r.center().y), Align2::LEFT_CENTER, text, crate::look::regular(10.5), col);
        }
    } else {
        let bar = app.bar_ticks().max(1) as f32;
        let step = if app.bar_w < 18.0 { 8 } else if app.bar_w < 34.0 { 4 } else if app.bar_w < 60.0 { 2 } else { 1 };
        let mut b = (t0 / bar).floor().max(0.0) as i32;
        while (b as f32) * bar <= t1 {
            if b % step == 0 {
                let x = x_of(b as f32 * bar);
                p.vline(x, r.min.y + 3.0..=r.max.y, Stroke::new(1.0, crate::look::ta_ruler_tick()));
                p.text(pos2(x + 3.0, r.center().y), Align2::LEFT_CENTER, format!("{}", b + 1), crate::look::regular(10.5), col);
            }
            b += 1;
        }
    }
}

/// View ▸ Grid Lines: the lanes show the bar lines.
pub fn grid_lines() -> bool {
    GRID_LINES.load(Ordering::Relaxed)
}

pub fn command(app: &mut App, name: &str) -> bool {
    match name {
        // Option-C / Name and Color ▸ Show/Hide Colors: the Colors palette (Live Loops cells
        // selected: liveloops.rs's)
        "Show/Hide Colors" if app.live_loops.selected.is_empty() => {
            // (the pointer over the Environment with objects selected: the palette colours them)
            let env_sel = app.hub.env.hovered && !app.hub.env.wins[app.hub.env.front].sel.is_empty();
            app.tm.ui.colors = if app.tm.ui.colors.is_some() { None } else if env_sel { Some(crate::trackhdr::ColorFor::Object) } else { Some(crate::trackhdr::ColorFor::Tracks) };
            true
        }
        "Grid Lines" => {
            GRID_LINES.fetch_xor(true, Ordering::Relaxed);
            true
        }
        "Secondary Ruler" => {
            SECONDARY.fetch_xor(true, Ordering::Relaxed);
            true
        }
        _ => false,
    }
}

pub fn checked(_app: &App, label: &str) -> Option<bool> {
    match label {
        "Grid Lines" => Some(grid_lines()),
        "Secondary Ruler" => Some(secondary_ruler()),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grid_lines_toggle() {
        let mut app = crate::tm::test_app();
        let on = grid_lines();
        assert!(command(&mut app, "Grid Lines"));
        assert_eq!(checked(&app, "Grid Lines"), Some(!on));
        assert!(command(&mut app, "Grid Lines"));
        assert_eq!(grid_lines(), on);
    }
}
