//! Touch and Latch as Logic writes them (live automation):
//!
//! - Touch: moving a control writes its values; when it is let go, the parameter returns to the
//!   automation it had there, over the Ramp Time (Settings ▸ Automation), and plays it as Read.
//! - Latch: the same, but once let go the last value stays and keeps replacing the existing
//!   automation until playback stops.
//!
//! A control counts as let go when the mouse button is up and it has not moved for a short
//! while (a hardware fader sends no "release": its moves just stop).

use std::collections::HashMap;
use std::time::Instant;

use crate::app::App;
use crate::automation::{self, AutoMode, Key};

/// How long a control must rest (mouse up) to count as let go.
const RELEASE_SECS: f64 = 0.15;

#[derive(Clone, Debug)]
struct Touch {
    /// The lane's points before this touch (what Touch returns to).
    before: Vec<(u32, u8)>,
    /// The last value written and where; when it moved last.
    value: u8,
    tick: u32,
    at: Instant,
    /// Let go (Latch: holding its value from here).
    released: bool,
}

#[derive(Clone, Debug, Default)]
pub struct State {
    touches: HashMap<(usize, Key), Touch>,
}

/// A control moved while writing in Touch or Latch: remembered (the lane as it was before the
/// touch began) — called before the new point goes in.
pub fn moved(app: &mut App, t: usize, key: Key, tick: u32, value: f32) {
    if !matches!(automation::mode(app, t), AutoMode::Touch | AutoMode::Latch) {
        return;
    }
    let before = automation::lane_of(app, t, key).map(|l| l.points.clone()).unwrap_or_default();
    let v = value.round().clamp(0.0, 127.0) as u8;
    let e = app.ax.touch.touches.entry((t, key)).or_insert_with(|| Touch { before: before.clone(), value: v, tick, at: Instant::now(), released: false });
    // (touched again after letting go: a new touch from here)
    if e.released {
        e.before = before;
        e.released = false;
    }
    e.value = v;
    e.tick = tick;
    e.at = Instant::now();
}

/// The value of a point list at `tick` (straight lines between points; before the first and
/// after the last: those points' values).
pub fn value_in(points: &[(u32, u8)], tick: u32) -> Option<u8> {
    let first = points.first()?;
    if tick <= first.0 {
        return Some(first.1);
    }
    for w in points.windows(2) {
        let ((a, va), (b, vb)) = (w[0], w[1]);
        if tick <= b {
            let f = if b > a { (tick - a) as f32 / (b - a) as f32 } else { 1.0 };
            return Some((va as f32 + (vb as f32 - va as f32) * f).round() as u8);
        }
    }
    points.last().map(|p| p.1)
}

/// Touch let go at `from`: the points of the existing automation return over `ramp` ticks
/// (what was written in between replaced by one point where the ramp ends, with the value the
/// automation had there).
pub fn touch_return(points: &mut Vec<(u32, u8)>, before: &[(u32, u8)], from: u32, ramp: u32) {
    let end = from + ramp.max(1);
    let Some(v) = value_in(before, end) else { return };
    points.retain(|p| p.0 <= from || p.0 > end);
    points.push((end, v));
    points.sort_by_key(|p| p.0);
}

/// Latch holding `value` from `from` to `to`: the existing points there replaced, a point at `to`.
pub fn latch_hold(points: &mut Vec<(u32, u8)>, from: u32, to: u32, value: u8) {
    if to <= from {
        return;
    }
    points.retain(|p| p.0 <= from || p.0 > to);
    points.push((to, value));
    points.sort_by_key(|p| p.0);
}

/// A group member's fader or pan moved with the one moved by hand (a linked group): written
/// to the member's own automation, as its own mode says (any member can lead; the points
/// belong to each strip, so they stay when the group is switched off or the member leaves).
pub fn group_member_moved(app: &mut App, s: usize, before: Option<(f32, f32, bool, bool)>, now: (f32, f32, bool, bool)) {
    if s >= crate::mixer::AUX {
        return;
    }
    let Some(b) = before else { return };
    if b.0 != now.0 {
        automation::record(app, s, automation::VOLUME, automation::db_to_logic(now.0));
    }
    if b.1 != now.1 {
        automation::record(app, s, automation::PAN, 64.0 + now.1 * 63.0);
    }
}

/// Each frame while playing: let-go controls return (Touch) or hold (Latch); playback stopped:
/// every touch ends.
pub fn frame(app: &mut App, ctx: &egui::Context, playing: bool) {
    if !playing {
        app.ax.touch.touches.clear();
        return;
    }
    if app.ax.touch.touches.is_empty() {
        return;
    }
    let down = ctx.input(|i| i.pointer.primary_down());
    let now = app.position() as u32;
    let ramp = crate::autoext::ramp_ticks(app);
    let keys: Vec<(usize, Key)> = app.ax.touch.touches.keys().copied().collect();
    for k in keys {
        let Some(e) = app.ax.touch.touches.get(&k).cloned() else { continue };
        let mode = automation::mode(app, k.0);
        let resting = !down && e.at.elapsed().as_secs_f64() > RELEASE_SECS;
        match mode {
            AutoMode::Touch if resting => {
                if let Some(l) = automation::lane_mut_key(app, k.0, k.1) {
                    touch_return(&mut l.points, &e.before, e.tick, ramp);
                }
                app.ax.touch.touches.remove(&k);
                app.dirty = true;
            }
            AutoMode::Latch if resting && now > e.tick => {
                if let Some(l) = automation::lane_mut_key(app, k.0, k.1) {
                    latch_hold(&mut l.points, e.tick, now, e.value);
                }
                if let Some(x) = app.ax.touch.touches.get_mut(&k) {
                    x.released = true;
                    x.tick = now;
                }
                app.dirty = true;
            }
            AutoMode::Touch | AutoMode::Latch => {}
            _ => {
                app.ax.touch.touches.remove(&k);
            }
        }
    }
    ctx.request_repaint();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn touch_returns_to_the_old_curve_over_the_ramp() {
        let before = vec![(0, 100), (4000, 100)];
        // written while touched: 1000..2000 at 50
        let mut pts = vec![(0, 100), (1000, 50), (1500, 50), (2000, 50), (4000, 100)];
        touch_return(&mut pts, &before, 2000, 200);
        assert_eq!(pts, vec![(0, 100), (1000, 50), (1500, 50), (2000, 50), (2200, 100), (4000, 100)]);
        // returning into a sloped line: its value there
        let before = vec![(0, 0), (1000, 100)];
        let mut pts = vec![(0, 0), (300, 20), (1000, 100)];
        touch_return(&mut pts, &before, 300, 200);
        assert_eq!(pts, vec![(0, 0), (300, 20), (500, 50), (1000, 100)]);
    }

    #[test]
    fn latch_replaces_what_follows() {
        let mut pts = vec![(0, 100), (1000, 50), (1500, 90), (1800, 10), (4000, 100)];
        latch_hold(&mut pts, 1000, 2000, 50);
        assert_eq!(pts, vec![(0, 100), (1000, 50), (2000, 50), (4000, 100)]);
        // nothing held backwards
        let mut same = pts.clone();
        latch_hold(&mut same, 2000, 1500, 50);
        assert_eq!(same, pts);
    }

    #[test]
    fn group_members_write_their_own_automation() {
        let mut app = crate::tm::test_app();
        app.auto_mode.insert(1, AutoMode::Latch);
        app.auto_mode.insert(2, AutoMode::Read);
        app.engine.lock().unwrap().playing = true;
        let before = Some((0.0, 0.0, false, false));
        group_member_moved(&mut app, 1, before, (-6.0, 0.0, false, false));
        group_member_moved(&mut app, 2, before, (-6.0, 0.0, false, false));
        let pts = |app: &App, t: usize| automation::lane_of(app, t, Key::channel(automation::VOLUME)).map_or(0, |l| l.points.len());
        assert!(pts(&app, 1) > 0, "the Latch member writes");
        assert_eq!(pts(&app, 2), 0, "the Read member only plays");
        // Touch: let go, the old line comes back; the touch is remembered until then
        app.auto_mode.insert(3, AutoMode::Touch);
        moved(&mut app, 3, Key::channel(automation::VOLUME), 100, 50.0);
        assert!(app.ax.touch.touches.contains_key(&(3, Key::channel(automation::VOLUME))));
        app.engine.lock().unwrap().playing = false;
    }

    #[test]
    fn values_between_points() {
        let p = vec![(100, 10), (200, 30)];
        assert_eq!(value_in(&p, 0), Some(10));
        assert_eq!(value_in(&p, 150), Some(20));
        assert_eq!(value_in(&p, 999), Some(30));
        assert_eq!(value_in(&[], 5), None);
    }
}
