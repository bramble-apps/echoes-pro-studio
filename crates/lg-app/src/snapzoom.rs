//! The Tracks area's Snap following the zoom, as Logic's: zoomed far out (a beat narrower than a
//! few points) the Snap menu's values are dimmed and Smart snap is used; with a Snap value too
//! fine for the zoom (zoomed far in on Ticks, Samples or Frames, or a fine value at any zoom),
//! normal drags move by the next larger grid unit that is wide enough to aim at (division, beat,
//! bar). Control-drag and Control-Shift-drag still go finer (regionparams::drag_snap).

use lg_core::regions::SnapMode;

use crate::app::App;

/// The narrowest grid step a normal drag moves by (points).
const MIN_STEP_PX: f64 = 4.0;

/// A beat narrower than this (points): "zoomed far out".
const FAR_OUT_BEAT_PX: f64 = 3.0;

/// The grid a normal drag uses: `g` (the Snap value's ticks), or the first of division, beat,
/// bar wide enough at `px_per_tick`.
pub fn grid(g: f64, px_per_tick: f64, division: f64, beat: f64, bar: f64) -> f64 {
    if g * px_per_tick >= MIN_STEP_PX {
        return g;
    }
    [division, beat, bar].into_iter().filter(|&c| c > g).find(|&c| c * px_per_tick >= MIN_STEP_PX).unwrap_or(bar.max(g))
}

pub fn far_out(px_per_tick: f64, beat: f64) -> bool {
    beat * px_per_tick < FAR_OUT_BEAT_PX
}

/// The Tracks area's points per tick.
pub fn px_per_tick(app: &App) -> f64 {
    app.bar_w as f64 / app.bar_ticks().max(1) as f64
}

fn beat(app: &App) -> f64 {
    let sig = app.project.as_ref().map_or((4, 4), |p| p.signature);
    lg_core::events::PPQ as f64 * 4.0 / sig.1.max(1) as f64
}

/// The Snap mode in effect: Smart when zoomed far out.
pub fn mode(app: &App, px_per_tick: f64) -> SnapMode {
    if far_out(px_per_tick, beat(app)) { SnapMode::Smart } else { app.arr.snap }
}

/// The Snap menu's values are dimmed (zoomed far out).
pub fn menu_dimmed(app: &App) -> bool {
    far_out(px_per_tick(app), beat(app))
}

/// The grid for a drag at this zoom (the Tracks area's snap_grid).
pub fn tracks_grid(app: &App, g: f64, px_per_tick: f64) -> f64 {
    let b = beat(app);
    let bar = app.bar_ticks() as f64;
    grid(g, px_per_tick, (lg_core::events::PPQ / 4) as f64, b, bar)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fine_snap_values_coarsen_with_the_zoom() {
        // a tick at 0.5 pt: drags move by the division (120 pt)
        assert_eq!(grid(1.0, 0.5, 240.0, 960.0, 3840.0), 240.0);
        // wide enough: the Snap value itself
        assert_eq!(grid(1.0, 8.0, 240.0, 960.0, 3840.0), 1.0);
        assert_eq!(grid(960.0, 0.01, 240.0, 960.0, 3840.0), 960.0);
        // a division 0.5 pt, a beat 1.9 pt: the bar
        assert_eq!(grid(240.0, 0.002, 240.0, 960.0, 3840.0), 3840.0);
        assert!(far_out(0.002, 960.0) && !far_out(0.05, 960.0));
    }

    #[test]
    fn far_out_uses_smart_snap_and_dims_the_menu() {
        let mut app = crate::tm::test_app();
        app.arr.snap = SnapMode::Beat;
        app.bar_w = 4.0;
        assert!(menu_dimmed(&app));
        assert_eq!(mode(&app, px_per_tick(&app)), SnapMode::Smart);
        app.bar_w = 200.0;
        assert!(!menu_dimmed(&app));
        assert_eq!(mode(&app, px_per_tick(&app)), SnapMode::Beat);
    }
}
