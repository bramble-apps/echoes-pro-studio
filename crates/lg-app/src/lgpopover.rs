//! Logic's popovers (macOS NSPopover, opaque): a solid rounded panel with a drop shadow and an
//! arrow pointing at what opened it, growing out of the arrow's tip as it opens. Shared by the
//! Browser's All Filters window and the track Icon palette.

use egui::{pos2, Color32, Pos2, Rect, Stroke};

/// The arrow: how far its tip stands off the panel, and its base along the edge.
pub const ARROW_DEPTH: f32 = 11.25;
pub const ARROW_BASE: f32 = 20.0;

fn dark() -> bool {
    !kn_ui::theme::is_light()
}

/// The panel's fill (opaque: no vibrancy).
pub fn fill() -> Color32 {
    if dark() { Color32::from_rgb(0x2f, 0x30, 0x31) } else { Color32::from_rgb(0xf2, 0xf2, 0xf4) }
}

/// Which side of the panel the arrow is on (the panel sits on the other side of the anchor).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Edge {
    /// The panel right of the anchor, the arrow on its left edge.
    Left,
    /// The panel below the anchor, the arrow on its top edge.
    Top,
    /// The panel left of the anchor, the arrow on its right edge (macOS 26's arrow: concave
    /// flanks flaring into the edge, a rounded tip; Logic 13's icon popover).
    Right,
}

/// Where a `size` panel goes for `anchor`: right of it when it fits on the screen, else below
/// it; kept on the screen. `gap`: between the anchor and the arrow's tip.
pub fn place(screen: Rect, anchor: Rect, size: egui::Vec2, gap: f32) -> (Rect, Edge) {
    let right = anchor.max.x + gap + ARROW_DEPTH;
    if right + size.x <= screen.max.x - 4.0 {
        // (the arrow a quarter of the way down, as Logic's popovers beside a header)
        let top = (anchor.center().y - size.y.min(160.0) / 2.0).clamp(screen.min.y + 4.0, (screen.max.y - 4.0 - size.y).max(screen.min.y + 4.0));
        return (Rect::from_min_size(pos2(right, top), size), Edge::Left);
    }
    let top = anchor.max.y + gap + ARROW_DEPTH;
    let left = (anchor.center().x - size.x / 2.0).clamp(screen.min.x + 4.0, (screen.max.x - 4.0 - size.x).max(screen.min.x + 4.0));
    (Rect::from_min_size(pos2(left, top), size), Edge::Top)
}

/// Where a `size` panel goes for `anchor`: left of it (Logic's icon popover), else right of it,
/// else below; vertically centred on the anchor and kept on the screen (the arrow slides).
pub fn place_left_first(screen: Rect, anchor: Rect, size: egui::Vec2, gap: f32) -> (Rect, Edge) {
    let top = (anchor.center().y - size.y / 2.0).clamp(screen.min.y + 8.0, (screen.max.y - 8.0 - size.y).max(screen.min.y + 8.0));
    let right = anchor.min.x - gap - ARROW_DEPTH;
    if right - size.x >= screen.min.x + 4.0 {
        return (Rect::from_min_size(pos2(right - size.x, top), size), Edge::Right);
    }
    let left = anchor.max.x + gap + ARROW_DEPTH;
    if left + size.x <= screen.max.x - 4.0 {
        return (Rect::from_min_size(pos2(left, top), size), Edge::Left);
    }
    place(screen, anchor, size, gap)
}

/// The arrow's tip for `anchor` on a panel at `win`.
pub fn tip(win: Rect, edge: Edge, anchor: Rect, radius: f32) -> Pos2 {
    match edge {
        Edge::Left => pos2(win.min.x - ARROW_DEPTH, anchor.center().y.clamp(win.min.y + radius + ARROW_BASE / 2.0, win.max.y - radius - ARROW_BASE / 2.0)),
        Edge::Top => pos2(anchor.center().x.clamp(win.min.x + radius + ARROW_BASE / 2.0, win.max.x - radius - ARROW_BASE / 2.0), win.min.y - ARROW_DEPTH),
        Edge::Right => pos2(win.max.x + ARROW_DEPTH, anchor.center().y.clamp(win.min.y + radius + CURVED_BASE / 2.0, win.max.y - radius - CURVED_BASE / 2.0)),
    }
}

/// The curved arrow's base along the edge, flares included (Logic 13: 30 pt for 11 pt deep).
pub const CURVED_BASE: f32 = 30.0;

/// The shadow, the panel and its arrow (pointing at `tip`).
pub fn paint(p: &egui::Painter, win: Rect, radius: f32, edge: Edge, tip: Pos2) {
    paint_with(p, win, radius, edge, tip, fill());
}

/// The same in a colour of its own.
pub fn paint_with(p: &egui::Painter, win: Rect, radius: f32, edge: Edge, tip: Pos2, fill: Color32) {
    p.add(egui::Shadow { offset: [0, 12], blur: 42, spread: 0, color: Color32::from_black_alpha(if dark() { 120 } else { 50 }) }.as_shape(win, radius));
    p.rect_filled(win, radius, fill);
    let h = ARROW_BASE / 2.0;
    let pts = match edge {
        Edge::Left => vec![pos2(win.min.x + 0.5, tip.y - h), tip, pos2(win.min.x + 0.5, tip.y + h)],
        Edge::Top => vec![pos2(tip.x + h, win.min.y + 0.5), tip, pos2(tip.x - h, win.min.y + 0.5)],
        Edge::Right => curved_arrow(win.max.x, tip),
    };
    // (macOS 26's popover: a hairline rim round the panel and its arrow)
    let rim = Stroke::new(1.0, if dark() { Color32::from_rgb(0x5a, 0x5a, 0x5a) } else { Color32::from_rgb(0xc8, 0xc8, 0xcc) });
    if edge == Edge::Right {
        p.rect_stroke(win, radius, rim, egui::StrokeKind::Inside);
    }
    // (the curved arrow is star-shaped from its first point, inside the panel: egui's fan fills it)
    p.add(egui::Shape::Path(egui::epaint::PathShape { points: pts.clone(), closed: true, fill, stroke: egui::epaint::PathStroke::NONE }));
    if edge == Edge::Right {
        // the rim along the arrow's outer edge (from the bump's first point to its last)
        let outer: Vec<Pos2> = pts[2..pts.len() - 1].iter().map(|q| pos2(q.x - 0.5, q.y)).collect();
        p.add(egui::Shape::line(outer, rim));
    }
}

/// The right-edge arrow's outline: a raised-cosine bump from the edge `x` out to `tip`, starting
/// from a point just inside the panel.
fn curved_arrow(x: f32, tip: Pos2) -> Vec<Pos2> {
    let h = CURVED_BASE / 2.0;
    let mut v = vec![pos2(x - 2.0, tip.y), pos2(x - 2.0, tip.y - h)];
    const N: usize = 24;
    for k in 0..=N {
        let t = -1.0 + 2.0 * k as f32 / N as f32;
        let bump = (1.0 + (std::f32::consts::PI * t).cos()) / 2.0;
        v.push(pos2(x + (tip.x - x) * bump, tip.y + t * h));
    }
    v.push(pos2(x - 2.0, tip.y + h));
    v
}

/// The opening animation, as a macOS popover's: the panel grows out of its arrow from 90% with a
/// small, quickly settling overshoot, and fades in over the first 0.12 s. Returns (scale, opacity,
/// still running).
pub fn pop_in(t: f32) -> (f32, f32, bool) {
    const DUR: f32 = 0.42;
    if t >= DUR {
        return (1.0, 1.0, false);
    }
    // a damped spring from 0.9 to 1 (peaks about 2% over, settles by DUR)
    let s = 1.0 - 0.1 * (-t * 14.0).exp() * (t * 22.0).cos();
    (s, (t / 0.12).min(1.0), true)
}

/// Seconds since the popover `key` opened (0 on its first frame; `open` false forgets it).
pub fn opened(ctx: &egui::Context, key: &str, open: bool) -> f64 {
    let id = egui::Id::unique(("lg-popover-opened", key));
    if !open {
        ctx.data_mut(|d| d.remove::<f64>(id));
        return 0.0;
    }
    let now = ctx.input(|i| i.time);
    ctx.data_mut(|d| now - *d.get_temp_mut_or_insert_with(id, || now))
}

/// Grows the popover's layer out of the arrow's tip.
pub fn grow(ctx: &egui::Context, layer: egui::LayerId, tip: Pos2, scale: f32) {
    ctx.set_transform_layer(layer, egui::emath::TSTransform::new((tip.to_vec2() * (1.0 - scale)).into(), scale));
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::vec2;

    #[test]
    fn beside_the_anchor_when_it_fits_else_below() {
        let screen = Rect::from_min_size(pos2(0.0, 0.0), vec2(1600.0, 1000.0));
        let icon = Rect::from_min_size(pos2(40.0, 200.0), vec2(26.0, 26.0));
        let (win, edge) = place(screen, icon, vec2(400.0, 300.0), 2.0);
        assert_eq!(edge, Edge::Left);
        assert!(win.min.x > icon.max.x + ARROW_DEPTH);
        let t = tip(win, edge, icon, 12.0);
        assert!((t.y - icon.center().y).abs() < 0.01 && t.x > icon.max.x);
        let near = Rect::from_min_size(pos2(1500.0, 200.0), vec2(26.0, 26.0));
        let (win, edge) = place(screen, near, vec2(400.0, 300.0), 2.0);
        assert_eq!(edge, Edge::Top);
        assert!(win.max.x <= screen.max.x && win.min.y > near.max.y);
        // Logic's icon popover: left of the icon, the arrow on its right edge at the icon's centre
        let icon = Rect::from_min_size(pos2(820.0, 190.0), vec2(26.0, 26.0));
        let (win, edge) = place_left_first(screen, icon, vec2(750.0, 402.0), 2.0);
        assert_eq!(edge, Edge::Right);
        assert!(win.max.x + ARROW_DEPTH <= icon.min.x && win.min.y >= 8.0);
        let t = tip(win, edge, icon, 12.0);
        assert!((t.y - icon.center().y).abs() < 0.01);
        // no room on the left: right of it
        let (_, edge) = place_left_first(screen, Rect::from_min_size(pos2(40.0, 190.0), vec2(26.0, 26.0)), vec2(750.0, 402.0), 2.0);
        assert_eq!(edge, Edge::Left);
    }
}
