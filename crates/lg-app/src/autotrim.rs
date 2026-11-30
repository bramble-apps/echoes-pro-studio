//! The Volume fader in Trim and Relative modes, as Logic's: while a track's automation mode
//! writes offsets (T-Touch / T-Latch, R-Touch / R-Latch / R-Write), its fader moves to the
//! centre of its travel and turns transparent. Dragging it from there trims: the distance from
//! the centre is the offset added to the level the fader had when the drag began (the curve's
//! value), and the writing in automation.rs records that as the Trim / Relative curve. Let go,
//! the fader goes back to the centre.

use crate::app::App;
use crate::automation::{self, AutoMode};

/// Strip `t`'s fader shows the trim display (centred, transparent).
pub fn shows(app: &App, t: usize) -> bool {
    let m = automation::mode(app, t);
    (app.ax.trim.contains(&t) && matches!(m, AutoMode::Touch | AutoMode::Latch)) || (app.ax.relative.contains(&t) && matches!(m, AutoMode::Touch | AutoMode::Latch | AutoMode::Write))
}

/// The level (dB) a trim drag to fader fraction `f` (0…1, the centre 0.5) gives from `base`:
/// the offset is the distance from the centre, half the travel = 64 automation steps.
pub fn trimmed(base_db: f32, f: f32) -> f32 {
    let off = (f.clamp(0.0, 1.0) - 0.5) * 128.0;
    automation::logic_to_db((automation::db_to_logic(base_db) + off).clamp(0.0, 127.0)).min(6.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_centre_is_no_offset_and_up_adds() {
        let base = -6.0;
        assert!((trimmed(base, 0.5) - base).abs() < 0.2, "{}", trimmed(base, 0.5));
        assert!(trimmed(base, 0.7) > base);
        assert!(trimmed(base, 0.3) < base);
        let mut app = crate::tm::test_app();
        app.auto_mode.insert(0, AutoMode::Touch);
        assert!(!shows(&app, 0));
        app.ax.trim.insert(0);
        assert!(shows(&app, 0), "T-Touch");
        app.auto_mode.insert(0, AutoMode::Write);
        assert!(!shows(&app, 0), "Trim has no Write");
        app.ax.trim.remove(&0);
        app.ax.relative.insert(0);
        assert!(shows(&app, 0), "R-Write");
    }
}
