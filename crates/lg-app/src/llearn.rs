//! Controller assignments for Live Loops cells and scenes (Logic: click a cell or a scene
//! trigger, then Logic Pro ▸ Control Surfaces ▸ Learn Assignment for “<cell>” or ⌘L). Learn mode
//! opens the Controller Assignments window; the next controller moved is assigned to the
//! selected cell or scene, as a key command that triggers it ("Trigger Live Loops Cell t-s",
//! "Trigger Live Loops Scene s"). Selecting another cell or scene while Learn is on assigns the
//! next controller to that one; Learn Mode, closing the window or ⌘L ends it (surfaces.rs).
//! Cells and scenes can so be mapped to the pads of matrix controllers.

use crate::app::App;

pub const COMMANDS: &[&str] = &[];

/// What a learned controller would trigger now: the selected cell (first one), else the
/// selected / focused scene, while the Live Loops grid is shown.
pub fn target(app: &App) -> Option<String> {
    let s = &app.live_loops;
    if s.view == crate::liveloops::View::TracksOnly {
        return None;
    }
    if let Some(&(t, sc)) = s.selected.iter().next() {
        return Some(cell_command(t, sc));
    }
    let sc = s.scene_sel.iter().next().copied().or(s.focused_scene.filter(|_| s.focused))?;
    Some(scene_command(sc))
}

pub fn cell_command(t: usize, sc: usize) -> String {
    format!("Trigger Live Loops Cell {}-{}", t + 1, sc + 1)
}

pub fn scene_command(sc: usize) -> String {
    format!("Trigger Live Loops Scene {}", sc + 1)
}

/// The name shown in "Learn Assignment for “…”": the cell's name (else its track's) or the
/// scene's (else its number).
pub fn target_name(app: &App) -> Option<String> {
    let s = &app.live_loops;
    target(app)?;
    if let Some(&(t, sc)) = s.selected.iter().next() {
        let named = s.cells.get(&(t, sc)).map(|c| c.name.clone()).filter(|n| !n.is_empty());
        return Some(named.unwrap_or_else(|| app.project.as_ref().and_then(|p| p.tracks.get(t)).map_or_else(|| format!("Cell {}", t + 1), |tr| tr.name.clone())));
    }
    let sc = s.scene_sel.iter().next().copied().or(s.focused_scene)?;
    let named = s.scene_opts.get(&sc).map(|o| o.name.clone()).filter(|n| !n.is_empty());
    Some(named.unwrap_or_else(|| format!("Scene {}", sc + 1)))
}

/// The Control Surfaces menu's Learn item as Logic names it for the selection.
pub fn menu_label(app: &App, label: &str) -> Option<String> {
    if !label.starts_with("Learn Assignment for") {
        return None;
    }
    // (else the last-touched Mixer or plug-in parameter, surflearn.rs)
    target_name(app).map(|n| format!("Learn Assignment for “{n}”")).or_else(|| crate::surflearn::menu_label(app, label))
}

/// Parses a trigger command: Some((track, scene)) for a cell, Some((usize::MAX, scene)) for a
/// scene.
pub fn parse(name: &str) -> Option<(usize, usize)> {
    if let Some(rest) = name.strip_prefix("Trigger Live Loops Cell ") {
        let (t, sc) = rest.split_once('-')?;
        return Some((t.trim().parse::<usize>().ok()?.checked_sub(1)?, sc.trim().parse::<usize>().ok()?.checked_sub(1)?));
    }
    let sc = name.strip_prefix("Trigger Live Loops Scene ")?.trim().parse::<usize>().ok()?.checked_sub(1)?;
    Some((usize::MAX, sc))
}

/// Runs a learned trigger: starts (or, playing, stops) the cell, or triggers the scene.
pub fn command(app: &mut App, name: &str) -> bool {
    let Some((t, sc)) = parse(name) else { return false };
    crate::liveloops::sync(app);
    if t == usize::MAX {
        crate::liveloops::trigger_scene(app, sc);
    } else if app.project.as_ref().is_some_and(|p| t < p.tracks.len()) {
        crate::liveloops::trigger(app, t, sc, false);
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn trigger_commands_round_trip() {
        assert_eq!(parse(&cell_command(2, 5)), Some((2, 5)));
        assert_eq!(parse(&scene_command(3)), Some((usize::MAX, 3)));
        assert_eq!(parse("Trigger Live Loops Cell 0-1"), None);
        assert_eq!(parse("Play"), None);
    }

    #[test]
    fn target_follows_selection() {
        let mut app = crate::tm::test_app();
        app.live_loops.view = crate::liveloops::View::Both;
        assert_eq!(target(&app), None);
        app.live_loops.scene_sel.insert(1);
        assert_eq!(target(&app).as_deref(), Some("Trigger Live Loops Scene 2"));
        assert_eq!(menu_label(&app, "Learn Assignment for “Solo”").as_deref(), Some("Learn Assignment for “Scene 2”"));
        app.live_loops.selected.insert((0, 3));
        assert_eq!(target(&app).as_deref(), Some("Trigger Live Loops Cell 1-4"));
    }
}
