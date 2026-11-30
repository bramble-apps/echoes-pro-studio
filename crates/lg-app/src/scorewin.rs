//! The Score Editor as its own window (Window ▸ Open Score Editor, ⌘5; the editor's Score tab
//! dragged out of the main window; Option-double-click in the Piano Roll), as Logic's: a
//! resizable window with the Score inspector (Part box) at its left and the Score beside it.
//! Several Score windows can be open, each with its own view state (display level, score set,
//! view mode, tools…); commands and keys act on the window under the pointer.
//!
//! Also the floating Part box windows: the Part box dragged out by its title, each with its own
//! groups; the chosen symbol is one for all of them (choosing in one shows it in the others).

use egui::{vec2, Rect, Sense};

use crate::app::App;
use crate::score;
use crate::scoreinsp::PartBox;

/// (Window ▸ Open Score Editor is registered in scorecmd.rs; it opens a window here.)
const OPEN: &[&str] = &["Open Score Editor", "Open Score Editor…"];

#[derive(Clone)]
pub struct ScoreWin {
    pub id: u64,
    pub st: score::State,
    pub at: Option<egui::Pos2>,
}

#[derive(Clone)]
pub struct PartWin {
    pub id: u64,
    pub pb: PartBox,
    pub at: Option<egui::Pos2>,
}

#[derive(Clone, Default)]
pub struct Wins {
    pub score: Vec<ScoreWin>,
    pub parts: Vec<PartWin>,
    next: u64,
    /// The Score window under the pointer last frame (commands go to it) and the window rects.
    pub hovered: Option<u64>,
    rects: Vec<(u64, Rect)>,
}

fn wid() -> egui::Id {
    egui::Id::unique("lg-score-windows")
}

pub fn wins(ctx: &egui::Context) -> Wins {
    ctx.data(|d| d.get_temp::<Wins>(wid())).unwrap_or_default()
}

fn with<R>(ctx: &egui::Context, f: impl FnOnce(&mut Wins) -> R) -> R {
    ctx.data_mut(|d| f(d.get_temp_mut_or_default::<Wins>(wid())))
}

/// Opens a new Score window (its view starts as the main Score's), at `at` when given.
pub fn open(ctx: &egui::Context, at: Option<egui::Pos2>) -> u64 {
    let st = score::state(ctx);
    open_with(ctx, st, at)
}

pub fn open_with(ctx: &egui::Context, st: score::State, at: Option<egui::Pos2>) -> u64 {
    with(ctx, |w| {
        w.next += 1;
        let id = w.next;
        w.score.push(ScoreWin { id, st, at });
        id
    })
}

/// Opens a floating Part box window with the given groups.
pub fn open_part_box(ctx: &egui::Context, pb: PartBox, at: Option<egui::Pos2>) -> u64 {
    with(ctx, |w| {
        w.next += 1;
        let id = w.next;
        w.parts.push(PartWin { id, pb, at });
        id
    })
}

/// The Score window under the pointer (key commands and Score commands act on it).
pub fn hovered(ctx: &egui::Context) -> Option<u64> {
    wins(ctx).hovered
}

/// Runs `f` with Score window `id`'s view state as the Score's (then keeps what `f` changed in
/// that window, and puts the main Score's state back).
pub fn with_window<R>(ctx: &egui::Context, id: u64, f: impl FnOnce() -> R) -> R {
    let Some(mut st) = wins(ctx).score.into_iter().find(|w| w.id == id).map(|w| w.st) else { return f() };
    let main = score::state(ctx);
    score::with_state(ctx, |s| std::mem::swap(s, &mut st));
    let r = f();
    let mine = score::state(ctx);
    score::with_state(ctx, |s| *s = main);
    with(ctx, |w| {
        if let Some(x) = w.score.iter_mut().find(|x| x.id == id) {
            x.st = mine;
        }
    });
    r
}

fn title(app: &App) -> String {
    let track = app.selected_region.and_then(|(t, _)| app.project.as_ref()?.tracks.get(t)).map(|t| t.name.clone());
    match track {
        Some(n) => format!("{n}: Score"),
        None => "Score".to_string(),
    }
}

/// Draws the open Score and Part box windows (once per frame).
pub fn show(app: &mut App, ctx: &egui::Context) {
    let all = wins(ctx);
    if all.score.is_empty() && all.parts.is_empty() {
        return;
    }
    let title = title(app);
    let mut closed: Vec<u64> = Vec::new();
    let mut rects: Vec<(u64, Rect)> = Vec::new();
    for w in &all.score {
        let mut open = true;
        let id = w.id;
        let mut win = egui::Window::new(title.clone()).id(egui::Id::new(("lg-score-window", id))).open(&mut open).default_size(vec2(900.0, 520.0)).min_size(vec2(420.0, 240.0)).resizable(true).collapsible(false);
        if let Some(at) = w.at {
            win = win.default_pos(at);
        }
        let r = with_window(ctx, id, || {
            win.show(ctx, |ui| {
                let size = vec2(ui.available_width().max(420.0), ui.available_height().max(240.0));
                let (area, _) = ui.allocate_exact_size(size, Sense::hover());
                // the Score inspector (Part box) at the left, as in Logic's Score window
                let iw = if area.width() > 640.0 { 240.0 } else { 0.0 };
                let insp = Rect::from_min_max(area.min, egui::pos2(area.min.x + iw, area.max.y));
                let music = Rect::from_min_max(egui::pos2(area.min.x + iw, area.min.y), area.max);
                ui.push_id(("score-window", id), |ui| {
                    if iw > 0.0 {
                        ui.scope_builder(egui::UiBuilder::new().id_salt("insp").max_rect(insp), |ui| crate::scoreinsp::show(app, ui, insp));
                    }
                    ui.scope_builder(egui::UiBuilder::new().id_salt("music").max_rect(music), |ui| score::show(app, ui, music));
                });
            })
        });
        if let Some(r) = r {
            rects.push((id, r.response.rect));
        }
        if !open {
            closed.push(id);
        }
    }
    for w in &all.parts {
        let mut open = true;
        let id = w.id;
        let mut pb = w.pb.clone();
        let mut win = egui::Window::new("Part Box").id(egui::Id::new(("lg-partbox-window", id))).open(&mut open).default_size(vec2(240.0, 360.0)).resizable(true).collapsible(false);
        if let Some(at) = w.at {
            win = win.default_pos(at);
        }
        win.show(ctx, |ui| {
            let size = vec2(ui.available_width().max(200.0), ui.available_height().max(200.0));
            let (area, _) = ui.allocate_exact_size(size, Sense::hover());
            ui.push_id(("partbox-window", id), |ui| crate::scoreinsp::floating_part_box(app, ui, area, &mut pb));
        });
        with(ctx, |x| {
            if let Some(p) = x.parts.iter_mut().find(|p| p.id == id) {
                p.pb = pb;
            }
        });
        if !open {
            closed.push(id);
        }
    }
    let pointer = ctx.pointer_hover_pos();
    // (the topmost window under the pointer: egui's layer order)
    let top = pointer.and_then(|pp| ctx.layer_id_at(pp)).map(|l| l.id);
    let hovered = rects.iter().find(|(id, r)| pointer.is_some_and(|pp| r.contains(pp)) && top.is_none_or(|t| t == egui::Id::new(("lg-score-window", *id)))).map(|x| x.0);
    with(ctx, |w| {
        w.score.retain(|x| !closed.contains(&x.id));
        w.parts.retain(|x| !closed.contains(&x.id));
        w.rects = rects;
        w.hovered = hovered;
    });
}

/// Window ▸ Open Score Editor (⌘5): a new Score window.
pub fn command(_app: &mut App, ctx: &egui::Context, name: &str) -> bool {
    if !OPEN.contains(&name) {
        return false;
    }
    open(ctx, None);
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_keep_their_own_view_state() {
        let ctx = egui::Context::default();
        score::with_state(&ctx, |s| s.set = Some(0));
        let a = open(&ctx, None);
        let b = open(&ctx, None);
        // window b shows another score set; the main Score and window a keep theirs
        with_window(&ctx, b, || score::with_state(&ctx, |s| s.set = Some(2)));
        assert_eq!(score::state(&ctx).set, Some(0));
        assert_eq!(with_window(&ctx, a, || score::state(&ctx).set), Some(0));
        assert_eq!(with_window(&ctx, b, || score::state(&ctx).set), Some(2));
        assert_eq!(wins(&ctx).score.len(), 2);
    }

    #[test]
    fn part_box_windows_have_their_own_groups() {
        let ctx = egui::Context::default();
        let mut pb = PartBox::default();
        pb.shown = vec![0, 3];
        open_part_box(&ctx, pb.clone(), None);
        pb.shown = vec![5];
        open_part_box(&ctx, pb, None);
        let w = wins(&ctx);
        assert_eq!(w.parts.len(), 2);
        assert_eq!(w.parts[0].pb.shown, vec![0, 3]);
        assert_eq!(w.parts[1].pb.shown, vec![5]);
    }
}
