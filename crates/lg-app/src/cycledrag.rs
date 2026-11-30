//! The cycle area in the Tracks area's ruler, as Logic's (apple-guide "Use the cycle area",
//! interactions/DRAGS.txt): the yellow (grey with Cycle off) strip in the upper ruler. Dragging
//! its middle (hand pointer) moves the whole cycle; dragging its left or right edge (resize
//! pointer) moves that locator; dragging in the upper ruler outside it draws a new one; all of
//! them turn Cycle on. A click on the strip toggles Cycle (tracks.rs). Snapping follows the Snap
//! setting; Control-drag goes by the division (a scaled grid zoomed in), Control-Shift by ticks.
//! A help tag shows the range while dragging and the LCD's locators follow (they read
//! `app.cycle`). Locator changes are not undo steps in Logic (Edit ▸ Undo leaves them), so none
//! is made here either.

use crate::app::App;

/// What a press in the upper ruler grabbed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Grab {
    /// The middle: the whole cycle moves.
    Move,
    /// The left locator (the start).
    Left,
    /// The right locator (the end).
    Right,
    /// Outside the cycle: a new one is drawn.
    New,
}

/// How near an edge (points) the press must be to grab the locator.
pub const EDGE_PX: f32 = 6.0;

/// What a press at `x` grabs with the cycle drawn from `xa` to `xb` (points). Narrow areas
/// keep a middle third to move them by.
pub fn grab_at(x: f32, xa: f32, xb: f32, has_cycle: bool) -> Grab {
    if !has_cycle || xb <= xa {
        return Grab::New;
    }
    let edge = EDGE_PX.min((xb - xa) / 3.0).max(2.0);
    if (x - xa).abs() <= edge {
        Grab::Left
    } else if (x - xb).abs() <= edge {
        Grab::Right
    } else if x > xa && x < xb {
        Grab::Move
    } else {
        Grab::New
    }
}

/// The cycle while dragging: `start` the cycle when the drag began, `from` and `to` the ticks
/// under the pointer at the start and now, `snap` the snapping in effect. The locators never
/// cross: an edge dragged past the other one stops a step short of it.
pub fn dragged(grab: Grab, start: (u32, u32), from: f32, to: f32, snap: &dyn Fn(f32) -> f32) -> (u32, u32) {
    let (a, b) = start;
    let len = b.saturating_sub(a);
    match grab {
        Grab::Move => {
            let l = snap((a as f32 + to - from).max(0.0)).max(0.0) as u32;
            (l, l + len)
        }
        Grab::Left => {
            let l = snap(a as f32 + to - from).max(0.0) as u32;
            (l.min(b.saturating_sub(1)), b)
        }
        Grab::Right => {
            let r = snap(b as f32 + to - from).max(0.0) as u32;
            (a, r.max(a + 1))
        }
        Grab::New => {
            let (x, y) = (snap(from.min(to)).max(0.0) as u32, snap(from.max(to)).max(0.0) as u32);
            (x, y)
        }
    }
}

/// The snapping for a cycle drag: Control-Shift (or Control-Option) by single ticks, Control
/// by the division (scaled when zoomed in), else the Tracks area's Snap (off: free).
pub fn snapper(app: &App, m: egui::Modifiers, px_per_tick: f32) -> Box<dyn Fn(f32) -> f32> {
    if m.ctrl && (m.shift || m.alt) {
        return Box::new(|t: f32| t.max(0.0).round());
    }
    if m.ctrl {
        let d = crate::regionparams::ctrl_step(app.division_ticks() as f64, px_per_tick as f64) as f32;
        return Box::new(move |t: f32| ((t / d).round() * d).max(0.0));
    }
    if !app.snap_on {
        return Box::new(|t: f32| t.max(0.0).round());
    }
    let g = crate::arranging::snap_grid(app, px_per_tick).max(1.0);
    Box::new(move |t: f32| ((t / g).round() * g).max(0.0))
}

/// The pointer over the upper ruler at `x`: the resize pointer at the locators, the hand over
/// the middle (Logic's).
pub fn cursor(grab: Grab) -> Option<egui::CursorIcon> {
    match grab {
        Grab::Left | Grab::Right => Some(egui::CursorIcon::ResizeHorizontal),
        Grab::Move => Some(egui::CursorIcon::Grab),
        Grab::New => None,
    }
}

/// The grab of the cycle drag in progress (kept between frames).
pub fn remember(ctx: &egui::Context, g: Option<Grab>) {
    ctx.data_mut(|d| match g {
        Some(g) => {
            d.insert_temp(egui::Id::unique("cycle-grab"), g);
        }
        None => d.remove::<Grab>(egui::Id::unique("cycle-grab")),
    });
}

pub fn current(ctx: &egui::Context) -> Option<Grab> {
    ctx.data(|d| d.get_temp::<Grab>(egui::Id::unique("cycle-grab")))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bars(t: f32) -> f32 {
        (t / 3840.0).round() * 3840.0
    }

    #[test]
    fn edges_middle_and_outside() {
        assert_eq!(grab_at(100.0, 100.0, 300.0, true), Grab::Left);
        assert_eq!(grab_at(104.0, 100.0, 300.0, true), Grab::Left);
        assert_eq!(grab_at(97.0, 100.0, 300.0, true), Grab::Left);
        // the press a whole edge width in (the headless check's bar-1 press) still takes the locator
        assert_eq!(grab_at(106.0, 100.0, 300.0, true), Grab::Left);
        assert_eq!(grab_at(294.0, 100.0, 300.0, true), Grab::Right);
        assert_eq!(grab_at(298.0, 100.0, 300.0, true), Grab::Right);
        assert_eq!(grab_at(200.0, 100.0, 300.0, true), Grab::Move);
        assert_eq!(grab_at(50.0, 100.0, 300.0, true), Grab::New);
        assert_eq!(grab_at(350.0, 100.0, 300.0, true), Grab::New);
        assert_eq!(grab_at(200.0, 100.0, 300.0, false), Grab::New);
        // a narrow area keeps a middle
        assert_eq!(grab_at(106.0, 100.0, 112.0, true), Grab::Move);
    }

    #[test]
    fn drags_move_resize_and_draw() {
        let s = (3840, 3 * 3840);
        // the middle: the whole cycle, same length, snapped to bars
        assert_eq!(dragged(Grab::Move, s, 7680.0, 7680.0 + 4000.0, &bars), (2 * 3840, 4 * 3840));
        // the left edge: only the start
        assert_eq!(dragged(Grab::Left, s, 3840.0, 0.0, &bars), (0, 3 * 3840));
        // the right edge: only the end
        assert_eq!(dragged(Grab::Right, s, 11520.0, 11520.0 + 7000.0, &bars), (3840, 5 * 3840));
        // edges never cross
        assert_eq!(dragged(Grab::Left, s, 3840.0, 20000.0, &bars), (3 * 3840 - 1, 3 * 3840));
        assert_eq!(dragged(Grab::Right, s, 11520.0, 0.0, &bars), (3840, 3841));
        // outside: a new range either way
        assert_eq!(dragged(Grab::New, s, 5.0 * 3840.0, 7.2 * 3840.0, &bars), (5 * 3840, 7 * 3840));
        assert_eq!(dragged(Grab::New, s, 7.0 * 3840.0, 4.9 * 3840.0, &bars), (5 * 3840, 7 * 3840));
        // never before the project's start
        assert_eq!(dragged(Grab::Move, s, 7680.0, 0.0, &bars), (0, 2 * 3840));
    }

    #[test]
    fn control_snaps_finer() {
        let app = crate::tm::test_app();
        let px = 0.02;
        let fine = snapper(&app, egui::Modifiers { ctrl: true, ..Default::default() }, px);
        let ticks = snapper(&app, egui::Modifiers { ctrl: true, shift: true, ..Default::default() }, px);
        let normal = snapper(&app, egui::Modifiers::NONE, px);
        assert_eq!(ticks(1234.4), 1234.0);
        let f = fine(1234.0);
        let n = normal(1234.0);
        assert!((f - 1234.0).abs() <= (n - 1234.0).abs(), "Control is at least as fine: {f} vs {n}");
        assert_eq!(f % app.division_ticks() as f32, 0.0);
    }
}
