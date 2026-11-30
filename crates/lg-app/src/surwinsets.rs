//! Surround Panner and 3D Object Panner windows saved in screensets ("Surround Panner
//! overview", "3D Object Panner parameters"): several can be open at once, and each screenset
//! brings back the panner windows it had (an unlocked one as it was left, a locked one as it was
//! locked). Saved with the project's settings.

use crate::app::App;

/// The open panner windows (strip, Link).
fn open(app: &App) -> Vec<(usize, bool)> {
    app.sur_ui.panners.iter().map(|w| (w.strip, w.link)).collect()
}

/// Remembers the windows open now for screenset `slot`.
pub fn capture(app: &mut App, slot: u32) {
    let v = open(app);
    app.sur_ui.sets.insert(slot, v);
}

/// Leaving screenset `from` for `to`: an unlocked one keeps the windows as they are now; then
/// `to`'s windows come back.
pub fn leave(app: &mut App, from: u32, to: u32) {
    let locked = app.screens.sets.iter().any(|s| s.slot == from && s.locked);
    if !locked {
        capture(app, from);
    }
    arrive(app, to);
}

/// Screenset `slot` shown: its panner windows replace the open ones (a screenset that never had
/// any recorded keeps what is open, as a new screenset starts like the current one).
pub fn arrive(app: &mut App, slot: u32) {
    let Some(wins) = app.sur_ui.sets.get(&slot).cloned() else { return };
    app.sur_ui.panners.clear();
    for (strip, link) in wins {
        crate::surround_ui::open_window(app, strip, link);
    }
}

const KEY: &str = "Surround Windows / ";

/// The screensets' panner windows as project settings lines.
pub fn store(app: &mut App) {
    let cur = app.screens.current;
    if !app.screens.sets.iter().any(|s| s.slot == cur && s.locked) {
        capture(app, cur);
    }
    app.proj.0.retain(|k, _| !k.starts_with(KEY));
    let lines: Vec<(String, String)> = app.sur_ui.sets.iter().filter(|(_, v)| !v.is_empty()).map(|(s, v)| (format!("{KEY}{s}"), v.iter().map(|(t, l)| format!("{t}:{}", *l as u8)).collect::<Vec<_>>().join(","))).collect();
    for (k, v) in lines {
        app.proj.0.insert(k, v);
    }
}

/// A project opened: the screensets' panner windows, the current one's open.
pub fn after_open(app: &mut App) {
    app.sur_ui.sets.clear();
    let read: Vec<(u32, Vec<(usize, bool)>)> = app
        .proj
        .0
        .iter()
        .filter_map(|(k, v)| {
            let slot = k.strip_prefix(KEY)?.parse().ok()?;
            let wins = v.split(',').filter_map(|w| w.split_once(':')).filter_map(|(t, l)| Some((t.parse().ok()?, l == "1"))).collect();
            Some((slot, wins))
        })
        .collect();
    for (s, w) in read {
        app.sur_ui.sets.insert(s, w);
    }
    let cur = app.screens.current;
    arrive(app, cur);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_screenset_keeps_its_panner_windows() {
        let mut a = crate::tm::test_app();
        crate::surround_ui::open_window(&mut a, 0, false);
        crate::surround_ui::open_window(&mut a, 1, false);
        assert_eq!(a.sur_ui.panners.len(), 2);
        // screenset 1 has two panners; screenset 2 starts like it, then closes one
        leave(&mut a, 1, 2);
        assert_eq!(a.sur_ui.panners.len(), 2);
        a.sur_ui.panners.pop();
        leave(&mut a, 2, 1);
        assert_eq!(a.sur_ui.panners.len(), 2);
        leave(&mut a, 1, 2);
        assert_eq!(a.sur_ui.panners.iter().map(|w| w.strip).collect::<Vec<_>>(), vec![0]);
        // saved and read back
        store(&mut a);
        a.sur_ui.sets.clear();
        a.sur_ui.panners.clear();
        a.screens.current = 1;
        after_open(&mut a);
        assert_eq!(a.sur_ui.panners.len(), 2);
    }
}
