//! Option-drag in the Tracks area's lower ruler: Option-click the lower strip and drag the
//! playhead's top down to zoom in, up to zoom out; the bar under the pointer stays where it is.

use crate::app::App;

/// The command names run here (build.rs and tool/checklist.py read this list).
#[allow(dead_code)]
pub const COMMANDS: &[&str] = &[];

/// A zoom drag: the press's y, the bar width then, and the bar position (in bars) that stays.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Zoom {
    y0: f32,
    w0: f32,
    keep: f32,
    keep_x: f32,
}

fn id() -> egui::Id {
    egui::Id::new("lg-ruler-option-zoom")
}

/// The zoom factor for a drag of `dy` points (down: in, up: out).
pub fn factor(dy: f32) -> f32 {
    (dy * 0.015).exp()
}

/// The bar width and scroll (bars) after a drag of `dy`: `keep` stays at `keep_x` points from
/// the lanes' left edge.
pub fn zoomed(w0: f32, dy: f32, keep: f32, keep_x: f32) -> (f32, f32) {
    let w = (w0 * factor(dy)).clamp(8.0, 1200.0);
    (w, (keep - keep_x / w).max(0.0))
}

/// An Option-press in the lower ruler starts a zoom drag (tracks.rs). `x` is the press's
/// distance from the lanes' left edge.
pub fn start(app: &App, ctx: &egui::Context, y: f32, x: f32) {
    let keep = x / app.bar_w + app.scroll_x;
    ctx.data_mut(|d| d.insert_temp(id(), Zoom { y0: y, w0: app.bar_w, keep, keep_x: x }));
}

pub fn active(ctx: &egui::Context) -> bool {
    ctx.data(|d| d.get_temp::<Zoom>(id())).is_some()
}

/// Each frame of the drag: the pointer at `y`.
pub fn drag(app: &mut App, ctx: &egui::Context, y: f32) {
    let Some(z) = ctx.data(|d| d.get_temp::<Zoom>(id())) else { return };
    let (w, s) = zoomed(z.w0, y - z.y0, z.keep, z.keep_x);
    app.bar_w = w;
    app.scroll_x = s;
    ctx.set_cursor_icon(egui::CursorIcon::ZoomIn);
}

pub fn stop(ctx: &egui::Context) {
    ctx.data_mut(|d| d.remove::<Zoom>(id()));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dragging_down_zooms_in_and_up_zooms_out_keeping_the_bar_under_the_pointer() {
        let (w, s) = zoomed(100.0, 60.0, 10.0, 300.0);
        assert!(w > 100.0);
        // (the bar 10 stays 300 pt in)
        assert!(((10.0 - s) * w - 300.0).abs() < 1e-3);
        let (w2, _) = zoomed(100.0, -60.0, 10.0, 300.0);
        assert!(w2 < 100.0);
        assert_eq!(zoomed(100.0, 0.0, 10.0, 300.0).0, 100.0);
        assert_eq!(zoomed(100.0, 5000.0, 10.0, 300.0).0, 1200.0);
    }
}
