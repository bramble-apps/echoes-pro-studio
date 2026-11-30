//! The Tracks-area ruler's units follow the zoom, as Logic's with the grid value Automatic (and
//! Smart Snap): zoomed out it counts bars; zoomed in, beats get numbers ("5.2") and the division
//! (sixteenths) gets ticks; further in the divisions get numbers ("5.2.3"). The finest unit
//! shown is the one Smart Snap uses (arranging::snap_grid: the finest line at least 8 pt apart).

use egui::{pos2, Align2, Color32, Painter, Rect, Stroke};

use crate::look;

/// The finest unit the ruler shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Unit {
    Bars,
    Beats,
    Divisions,
}

/// Points between ticks before a unit gets its ticks, and before it gets numbers.
const TICK_PX: f32 = 8.0;
const LABEL_PX: f32 = 38.0;

/// The unit shown at a beat width (points) with `divs` divisions per beat.
pub fn unit(beat_w: f32, divs: i32) -> Unit {
    if divs > 1 && beat_w / divs as f32 >= TICK_PX {
        Unit::Divisions
    } else if beat_w >= TICK_PX {
        Unit::Beats
    } else {
        Unit::Bars
    }
}

/// Divisions (sixteenths) per beat for a signature's denominator.
pub fn divs_per_beat(den: u8) -> i32 {
    (16 / den.max(1) as i32).max(1)
}

/// The labels for one bar: beat and division numbers where there is room, division ticks.
#[allow(clippy::too_many_arguments)]
pub fn bar(rp: &Painter, x: f32, bar_no: i32, beat_w: f32, beats: i32, divs: i32, upper: Rect, lower: Rect, col: &dyn Fn(f32) -> Color32) {
    let u = unit(beat_w, divs);
    if u == Unit::Bars {
        return;
    }
    let div_w = beat_w / divs.max(1) as f32;
    for k in 0..beats {
        let bx = x + k as f32 * beat_w;
        if k > 0 && beat_w >= LABEL_PX {
            rp.text(pos2(bx + 3.0, upper.min.y + 3.0), Align2::LEFT_TOP, format!("{bar_no}.{}", k + 1), look::regular(10.0), col(bx + 3.0).gamma_multiply(0.75));
        }
        if u == Unit::Divisions {
            for d in 1..divs {
                let dx = bx + d as f32 * div_w;
                rp.vline(dx, lower.max.y - 4.0..=lower.max.y, Stroke::new(1.0, look::ta_ruler_tick()));
                if div_w >= LABEL_PX {
                    rp.text(pos2(dx + 3.0, upper.min.y + 3.0), Align2::LEFT_TOP, format!("{bar_no}.{}.{}", k + 1, d + 1), look::regular(10.0), col(dx + 3.0).gamma_multiply(0.6));
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_units_follow_the_zoom_like_smart_snap() {
        assert_eq!(unit(4.0, 4), Unit::Bars);
        assert_eq!(unit(20.0, 4), Unit::Beats);
        assert_eq!(unit(40.0, 4), Unit::Divisions);
        assert_eq!(divs_per_beat(4), 4);
        assert_eq!(divs_per_beat(8), 2);
        // the finest unit shown is Smart Snap's grid (8 pt apart)
        let ppt = |beat_w: f32| beat_w as f64 / lg_core::events::PPQ as f64;
        for (beat_w, want) in [(4.0, Unit::Bars), (20.0, Unit::Beats), (40.0, Unit::Divisions)] {
            let g = lg_core::regions::snap_grid(lg_core::regions::SnapMode::Smart, (4, 4), lg_core::events::PPQ / 4, 120.0, ppt(beat_w), 8.0);
            let shown = match unit(beat_w, 4) {
                Unit::Bars => 4.0 * lg_core::events::PPQ as f64,
                Unit::Beats => lg_core::events::PPQ as f64,
                Unit::Divisions => lg_core::events::PPQ as f64 / 4.0,
            };
            assert_eq!(unit(beat_w, 4), want);
            assert_eq!(g, shown);
        }
    }
}
