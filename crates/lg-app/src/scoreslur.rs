//! Slurs and crescendi in the Score: their drawing and hit area, the handles of a selected one
//! (the ends move its start and length, two inner handles bend a slur, the open end's two
//! handles change a crescendo's opening angle), the slur shortcut menus (automatic and
//! manual), and Option-Up / Option-Down on a selected chord symbol.
//!
//! A slur symbol's `align` holds its curve height and a crescendo's its opening, in tenths of a
//! staff space (0 = the automatic one); `dx` / `dy` (Horizontal / Vertical Pos) place it.

use crate::app::App;
use egui::{self, pos2, vec2, Color32, Pos2, Rect, Sense, Stroke};
use lg_core::score::{Symbol, SymbolKind};

/// Slurs and crescendi / decrescendi.
pub fn is_line(k: SymbolKind) -> bool {
    matches!(k, SymbolKind::SlurUp | SymbolKind::SlurDown | SymbolKind::Crescendo | SymbolKind::Decrescendo)
}

/// A slur's ends and bow (the control points' height; negative is up).
pub struct SlurGeo {
    pub a: Pos2,
    pub b: Pos2,
    pub lift: f32,
}

pub fn slur_geo(s: &Symbol, x: f32, x2: f32, top: f32, bottom: f32, sp: f32) -> SlurGeo {
    let up = s.kind == SymbolKind::SlurUp;
    let d = if up { -1.0 } else { 1.0 };
    // (Layout > Slurs: the ends' distances, the bow's height)
    let o = crate::scorelayout::with(|o| (o.slur_dx, o.slur_dy, o.slur_height));
    let (ox, oy) = (s.dx as f32 * sp / 10.0, -(s.dy as f32) * sp / 10.0);
    let y = if up { top - sp } else { bottom + sp } + d * o.1 * sp + oy;
    let lift = if s.align > 0 { d * s.align as f32 * sp / 10.0 } else { d * (1.2 * sp + (x2 - x) * 0.05).min(3.0 * sp) * o.2 };
    SlurGeo { a: pos2(x + 0.6 * sp - o.0 * sp + ox, y), b: pos2(x2.max(x + 2.0 * sp) + o.0 * sp + ox, y), lift }
}

/// The crescendo's closed point and the two ends of its open side.
pub struct HairGeo {
    pub closed: Pos2,
    pub top: Pos2,
    pub bottom: Pos2,
}

/// Half the opening of a hairpin in tenths of a staff space.
pub fn half_opening(s: &Symbol) -> f32 {
    if s.align > 0 { s.align as f32 } else { 7.0 }
}

pub fn hair_geo(s: &Symbol, x: f32, x2: f32, bottom: f32, sp: f32) -> HairGeo {
    let y = bottom + 3.2 * sp - s.dy as f32 * sp / 10.0;
    let ox = s.dx as f32 * sp / 10.0;
    let h = half_opening(s) * sp / 10.0;
    let (open, close) = if s.kind == SymbolKind::Crescendo { (x2 + ox, x + ox) } else { (x + ox, x2 + ox) };
    HairGeo { closed: pos2(close, y), top: pos2(open, y - h), bottom: pos2(open, y + h) }
}

/// Draws a slur (the bezier of `score::curve`); the rectangle to select and hit it by.
pub fn draw_slur(p: &egui::Painter, s: &Symbol, x: f32, x2: f32, bottom: f32, sp: f32, col: Color32) -> Rect {
    let top = bottom - 4.0 * sp;
    let g = slur_geo(s, x, x2, top, bottom, sp);
    let o = crate::scorelayout::with(|o| (o.slur, o.slur_round));
    crate::score::curve(p, g.a, g.b, g.lift, sp, col, o.0, o.1);
    let y2 = g.a.y + g.lift * 0.8;
    Rect::from_min_max(pos2(g.a.x.min(g.b.x), g.a.y.min(y2) - 0.3 * sp), pos2(g.a.x.max(g.b.x), g.a.y.max(y2) + 0.3 * sp))
}

/// Draws a crescendo / decrescendo; its selectable rectangle.
pub fn draw_hairpin(p: &egui::Painter, s: &Symbol, x: f32, x2: f32, bottom: f32, sp: f32, col: Color32) -> Rect {
    let g = hair_geo(s, x, x2, bottom, sp);
    let st = Stroke::new(1.2 * crate::scorelayout::with(|o| o.hairpin), col);
    p.line_segment([g.closed, g.top], st);
    p.line_segment([g.closed, g.bottom], st);
    let h = (g.bottom.y - g.top.y).max(1.6 * sp);
    Rect::from_center_size(pos2((g.closed.x + g.top.x) / 2.0, g.closed.y), vec2((g.top.x - g.closed.x).abs().max(1.0), h))
}

/// A handle of a selected slur or crescendo.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum H {
    Start,
    End,
    /// A slur's inner handles (a quarter and three quarters along).
    Bow(u8),
    /// A crescendo's open end (top or bottom): the opening angle (and the length).
    Open(bool),
}

/// The point of a slur's bow a fraction `t` along (the handles sit on it).
fn bow_at(g: &SlurGeo, round: f32, t: f32) -> Pos2 {
    let f = (0.25 - round * 0.2).clamp(0.02, 0.45);
    let w = g.b.x - g.a.x;
    let u = 1.0 - t;
    let xs = [g.a.x, g.a.x + w * f, g.a.x + w * (1.0 - f), g.b.x];
    let x = u * u * u * xs[0] + 3.0 * u * u * t * xs[1] + 3.0 * u * t * t * xs[2] + t * t * t * xs[3];
    pos2(x, g.a.y + g.lift * 3.0 * u * t)
}

pub fn handles(s: &Symbol, x: f32, x2: f32, bottom: f32, sp: f32) -> Vec<(H, Pos2)> {
    let top = bottom - 4.0 * sp;
    if matches!(s.kind, SymbolKind::SlurUp | SymbolKind::SlurDown) {
        let g = slur_geo(s, x, x2, top, bottom, sp);
        let round = crate::scorelayout::with(|o| o.slur_round);
        vec![(H::Start, g.a), (H::End, g.b), (H::Bow(1), bow_at(&g, round, 0.25)), (H::Bow(2), bow_at(&g, round, 0.75))]
    } else {
        let g = hair_geo(s, x, x2, bottom, sp);
        let closed = if s.kind == SymbolKind::Crescendo { H::Start } else { H::End };
        vec![(closed, g.closed), (H::Open(true), g.top), (H::Open(false), g.bottom)]
    }
}

/// The symbol after handle `h` is dragged to `ptr` (`base_y`: the slur's baseline or the
/// hairpin's axis; `tick`: the pointer's bar position, already snapped).
pub fn dragged(h: H, s: &Symbol, ptr: Pos2, base_y: f32, sp: f32, tick: u32, grid: u32) -> Symbol {
    let grid = grid.max(1);
    let end = s.tick + s.len;
    let mut n = s.clone();
    let set_start = |n: &mut Symbol| {
        let t = tick.min(end.saturating_sub(grid));
        n.tick = t;
        n.len = end - t;
    };
    let set_end = |n: &mut Symbol| n.len = tick.saturating_sub(s.tick).max(grid);
    match h {
        H::Start => set_start(&mut n),
        H::End => set_end(&mut n),
        H::Bow(_) => {
            let d = if s.kind == SymbolKind::SlurUp { -1.0 } else { 1.0 };
            // (the handle's height is 9/16 of the control points')
            let lift = d * (ptr.y - base_y) / 0.5625;
            n.align = (lift.max(0.3 * sp) / sp * 10.0).round().clamp(3.0, 250.0) as u8;
        }
        H::Open(_) => {
            n.align = ((ptr.y - base_y).abs() / sp * 10.0).round().clamp(1.0, 60.0) as u8;
            if s.kind == SymbolKind::Crescendo {
                set_end(&mut n);
            } else {
                set_start(&mut n);
            }
        }
    }
    n
}

/// The bar positions of a track's notes (a slur's ends snap to them).
pub fn note_ticks(app: &App, t: usize) -> Vec<u32> {
    let mut v: Vec<u32> = app.project.as_ref().and_then(|p| p.tracks.get(t)).map(|tr| tr.regions.iter().filter(|r| r.audio.is_none()).flat_map(|r| r.notes.iter().map(|n| n.pos)).collect()).unwrap_or_default();
    v.sort_unstable();
    v.dedup();
    v
}

/// The nearest of `ticks` to `at` (or `at` rounded to `grid` when there are none).
pub fn snap_tick(at: f32, ticks: &[u32], grid: u32) -> u32 {
    let at = at.max(0.0);
    match ticks.iter().min_by(|a, b| (**a as f32 - at).abs().total_cmp(&(**b as f32 - at).abs())) {
        Some(&t) => t,
        None => ((at / grid.max(1) as f32).round() as u32) * grid.max(1),
    }
}

/// The handles of the selected slur or crescendo `si` of track `tid` (track index `t`), drawn
/// and draggable; one undo step per drag. Dragging the right end past the editor's right
/// border scrolls the view along.
#[allow(clippy::too_many_arguments)]
pub fn handles_ui(app: &mut App, ui: &mut egui::Ui, li: usize, t: usize, tid: u64, si: usize, s: &Symbol, x: f32, x2: f32, bottom: f32, sp: f32, music: Rect, col: Color32, tick_of: &dyn Fn(f32) -> f32, grid: u32) {
    let base_y = if matches!(s.kind, SymbolKind::SlurUp | SymbolKind::SlurDown) { slur_geo(s, x, x2, bottom - 4.0 * sp, bottom, sp).a.y } else { hair_geo(s, x, x2, bottom, sp).closed.y };
    let slur = matches!(s.kind, SymbolKind::SlurUp | SymbolKind::SlurDown);
    let ticks = if slur { note_ticks(app, t) } else { Vec::new() };
    for (h, pos) in handles(s, x, x2, bottom, sp) {
        let r = Rect::from_center_size(pos, vec2(7.0, 7.0));
        let inner = matches!(h, H::Bow(_));
        if inner {
            ui.painter().circle_filled(pos, 3.5, col);
        } else {
            ui.painter().rect_filled(r, 0.0, col);
        }
        let resp = ui.interact(r.expand(3.0), ui.scope_id().with(("sc-sh", li, tid, si, h)), Sense::drag());
        if resp.hovered() || resp.dragged() {
            ui.ctx().set_cursor_icon(if inner || matches!(h, H::Open(_)) { egui::CursorIcon::ResizeVertical } else { egui::CursorIcon::ResizeHorizontal });
        }
        if resp.drag_started() {
            app.checkpoint(match (slur, inner) {
                (true, true) => "Change Slur Curve",
                (true, false) => "Change Slur Length",
                _ => "Change Crescendo",
            });
        }
        if resp.dragged() {
            if let Some(ptr) = ui.ctx().input(|i| i.pointer.interact_pos()) {
                let at = tick_of(ptr.x - 0.8 * sp);
                let tick = if slur { snap_tick(at, &ticks, grid) } else { ((at / grid.max(1) as f32).round() as u32) * grid.max(1) };
                let n = dragged(h, s, ptr, base_y, sp, tick, grid);
                if let Some(x) = app.project.as_mut().and_then(|p| p.score.track_mut(tid).symbols.get_mut(si)) {
                    *x = n;
                }
                if ptr.x > music.max.x - 6.0 && matches!(h, H::End | H::Open(_)) {
                    ui.scroll_with_delta(vec2(-12.0, 0.0));
                }
            }
        }
        if resp.drag_stopped() {
            app.after_edit();
        }
    }
}

/// The body of a slur symbol's shortcut menu: its direction, the layout settings.
pub fn slur_symbol_menu(app: &mut App, ctx: &egui::Context, ui: &mut egui::Ui, tid: u64, si: usize) {
    for (label, kind) in [("Slur Above", SymbolKind::SlurUp), ("Slur Below", SymbolKind::SlurDown)] {
        if ui.button(label).clicked() {
            app.checkpoint(label);
            if let Some(x) = app.project.as_mut().and_then(|p| p.score.track_mut(tid).symbols.get_mut(si)) {
                x.kind = kind;
            }
            app.after_edit();
            ui.close();
        }
    }
    if ui.button("Reset Curve").clicked() {
        app.checkpoint("Reset Slur Curve");
        if let Some(x) = app.project.as_mut().and_then(|p| p.score.track_mut(tid).symbols.get_mut(si)) {
            x.align = 0;
        }
        app.after_edit();
        ui.close();
    }
    ui.separator();
    if ui.button("Settings: Extended Layout").clicked() {
        crate::scorecmd::command(app, ctx, "Settings: Extended Layout");
        ui.close();
    }
}

/// The body of an automatic slur's shortcut menu (the slur belongs to note `idx` of region `rix`
/// of track `t`); the note is selected so the commands act on its slur.
pub fn auto_slur_menu(app: &mut App, ctx: &egui::Context, ui: &mut egui::Ui, t: usize, rix: usize, idx: usize) {
    for (label, cmd) in [("Slur Above", "Slur Above"), ("Slur Below", "Slur Below"), ("Slur Auto Direction", "Slur Auto Direction"), ("Convert to Manual Slur", "Convert Auto Slur")] {
        if ui.button(label).clicked() {
            app.selected_region = Some((t, rix));
            app.selected_notes = vec![idx];
            crate::scorecmd::command(app, ctx, cmd);
            ui.close();
        }
    }
    ui.separator();
    if ui.button("Settings: Extended Layout").clicked() {
        crate::scorecmd::command(app, ctx, "Settings: Extended Layout");
        ui.close();
    }
}

/// Option-Up / Option-Down (the transpose key commands) on a selected chord symbol: it moves a
/// semitone. False when no chord symbol is selected in the Score.
pub fn command(app: &mut App, ctx: &egui::Context, name: &str) -> bool {
    let by = if name.starts_with("Transpose KeySignature/Chord/Region/Event +1") {
        1
    } else if name.starts_with("Transpose KeySignature/Chord/Region/Event -1") {
        -1
    } else {
        return false;
    };
    if crate::scorewin::hovered(ctx).is_none() && (app.bottom != crate::app::Bottom::PianoRoll || crate::score::editor_tab(app, ctx) != crate::score::EditorTab::Score) {
        return false;
    }
    let Some((tid, si)) = crate::score::state(ctx).sel_symbol else { return false };
    let Some(sym) = app.project.as_ref().and_then(|p| p.score.track(tid)?.symbols.get(si)).cloned() else { return false };
    if sym.kind != SymbolKind::Chord {
        return false;
    }
    app.checkpoint("Transpose Chord Symbol");
    if let Some(x) = app.project.as_mut().and_then(|p| p.score.track_mut(tid).symbols.get_mut(si)) {
        x.text = crate::scorechord::transpose(&sym.text, by, by < 0);
    }
    app.after_edit();
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    fn slur() -> Symbol {
        Symbol { tick: 960, len: 1920, kind: SymbolKind::SlurUp, ..Default::default() }
    }

    #[test]
    fn slur_and_hairpin_are_hit_areas() {
        let ctx = egui::Context::default();
        // (the output's texture deltas aren't applied here)
        std::mem::forget(ctx.run_ui(Default::default(), |ui| {
            let p = ui.painter().clone();
            let r = draw_slur(&p, &slur(), 100.0, 200.0, 100.0, 8.0, Color32::BLACK);
            assert!(r.width() > 90.0 && r.height() > 2.0);
            let h = Symbol { kind: SymbolKind::Crescendo, ..slur() };
            let r = draw_hairpin(&p, &h, 100.0, 200.0, 100.0, 8.0, Color32::BLACK);
            assert!(r.width() > 90.0);
        }));
    }

    #[test]
    fn bow_handle_changes_the_curve_height() {
        let s = slur();
        let hs = handles(&s, 100.0, 200.0, 100.0, 8.0);
        assert_eq!(hs.len(), 4);
        let base = slur_geo(&s, 100.0, 200.0, 68.0, 100.0, 8.0).a.y;
        // dragging the inner handle 10 points above the baseline: a higher bow
        let n = dragged(H::Bow(1), &s, pos2(130.0, base - 10.0), base, 8.0, 0, 240);
        assert!(n.align > 0);
        let g = slur_geo(&n, 100.0, 200.0, 68.0, 100.0, 8.0);
        assert!((g.lift.abs() - 10.0 / 0.5625).abs() < 1.0);
        // an automatic slur has none stored
        assert_eq!(s.align, 0);
    }

    #[test]
    fn ends_and_opening() {
        let s = slur();
        let n = dragged(H::End, &s, pos2(0.0, 0.0), 0.0, 8.0, 3840, 240);
        assert_eq!((n.tick, n.len), (960, 2880));
        let n = dragged(H::Start, &s, pos2(0.0, 0.0), 0.0, 8.0, 0, 240);
        assert_eq!((n.tick, n.len), (0, 2880));
        // a slur can't be dragged shorter than a grid step
        assert_eq!(dragged(H::End, &s, pos2(0.0, 0.0), 0.0, 8.0, 0, 240).len, 240);
        let c = Symbol { kind: SymbolKind::Crescendo, ..slur() };
        assert_eq!(half_opening(&c), 7.0);
        let n = dragged(H::Open(true), &c, pos2(200.0, 80.0), 100.0, 8.0, 3840, 240);
        // 20 points = 25 tenths of a staff space; the right end moved with it
        assert_eq!((n.align, n.len), (25, 2880));
        assert_eq!(half_opening(&n), 25.0);
        // slur ends snap to the nearest note
        assert_eq!(snap_tick(1200.0, &[0, 960, 1920], 240), 960);
        assert_eq!(snap_tick(1200.0, &[], 240), 1200);
    }

    #[test]
    fn triple_quantize_values() {
        let names: Vec<&str> = lg_notation::Quant::CHOICES.iter().map(|c| c.0).collect();
        for n in ["3", "6", "12", "24", "48", "96", "192", "384"] {
            assert!(names.contains(&n), "{n}");
        }
        // 12 is a quarter-note triplet; every step halves the one before
        let straight = |n: &str| lg_notation::Quant::CHOICES.iter().find(|c| c.0 == n).unwrap().1.straight;
        assert_eq!((straight("6"), straight("12"), straight("24"), straight("48"), straight("384")), (1280, 640, 320, 160, 20));
    }

    #[test]
    fn option_arrows_transpose_a_selected_chord() {
        let ctx = egui::Context::default();
        let mut app = crate::tm::test_app();
        let id = app.project.as_ref().unwrap().tracks[0].extra.id;
        app.project.as_mut().unwrap().score.track_mut(id).symbols.push(Symbol { kind: SymbolKind::Chord, text: "C".into(), ..Default::default() });
        // (no Score shown / selected: not ours)
        assert!(!command(&mut app, &ctx, "Transpose KeySignature/Chord/Region/Event +1 Semitone, Nudge Automation Up 1 Step or Move Marquee Selection Up 1 Track"));
        assert!(!command(&mut app, &ctx, "Something else"));
    }
}
