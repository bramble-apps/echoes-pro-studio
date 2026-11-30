//! Logic: "Start Logic Pro and immediately press and hold the Option key: start Logic Pro without
//! a project". The Startup Action waits for the window's first moments: Alt (Option) held then
//! (winit reports the held modifiers when the window gets the keyboard focus) starts with an
//! empty project and no dialog, as the "Do Nothing" action; otherwise the Startup Action runs.

use std::cell::Cell;

use crate::app::App;

pub const COMMANDS: &[&str] = &[];

/// How long after the first frame a held Alt still counts.
pub const WINDOW_SECS: f64 = 0.6;

thread_local! {
    /// The Startup Action waits: the first frame's time once it has been seen.
    static PENDING: Cell<Option<Option<f64>>> = const { Cell::new(None) };
}

/// Instead of running the Startup Action now (App::new), wait for the first frames.
pub fn defer() {
    PENDING.with(|p| p.set(Some(None)));
}

/// What to do at `now` seconds, the first frame having been at `t0`, with Alt held or not:
/// Some(true) start without a project, Some(false) run the Startup Action, None wait.
pub fn decide(t0: f64, now: f64, alt: bool) -> Option<bool> {
    if alt {
        Some(true)
    } else if now - t0 >= WINDOW_SECS {
        Some(false)
    } else {
        None
    }
}

/// Each frame (App::ui): runs the deferred Startup Action, or starts without a project.
pub fn frame(app: &mut App, ctx: &egui::Context) {
    let Some(first) = PENDING.with(|p| p.get()) else { return };
    let (now, alt) = ctx.input(|i| (i.time, i.modifiers.alt));
    let t0 = first.unwrap_or(now);
    PENDING.with(|p| p.set(Some(Some(t0))));
    match decide(t0, now, alt) {
        None => ctx.request_repaint(),
        Some(no_project) => {
            PENDING.with(|p| p.set(None));
            if no_project {
                crate::prefs::sync_startup_statics(app);
                app.set_project(crate::demo::empty(), true);
                app.file = None;
            } else {
                crate::prefs::startup(app);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn alt_in_the_first_moments_skips_the_project() {
        assert_eq!(decide(1.0, 1.0, true), Some(true));
        assert_eq!(decide(1.0, 1.3, true), Some(true));
        assert_eq!(decide(1.0, 1.3, false), None);
        assert_eq!(decide(1.0, 1.0 + WINDOW_SECS, false), Some(false));
    }
}
