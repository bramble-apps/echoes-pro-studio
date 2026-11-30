//! Menu items whose label (Logic's submenu leaf, e.g. Edit ▸ Split ▸ Regions at Playhead) names
//! a command Studio already runs under its key-command name: routed to it here, before the
//! generic "isn't available yet" fall-through. Plus the few that needed their own code: the
//! Event List's Select ▸ Events at Playhead / Locators and Event Start / End to Playhead, Show
//! Audio File in Finder, the Tracks area's Drag modes by their short names.

use crate::app::App;

/// The menu labels handled here (checklist.py reads this list).
pub const COMMANDS: &[&str] = &[
    "Regions at Playhead", "Regions at Rounded Playhead", "Regions at Locators", "Crop Outside Locators", "Next Region", "Previous Region", "Join per Tracks",
    "Show Event Float", "Show Region Inspector Float", "Name Track by Region/Cell Name", "Color Track by Region/Cell Color", "Show Audio File in Finder",
    "Events at Playhead", "Events at Rounded Playhead", "Events at Locators", "Event Start to Playhead", "Event End to Playhead",
    "X-Fade", "Shuffle R", "Shuffle L", "Layout Tool", "Voice Separation Tool", "Resize Tool", "Camera Tool",
];

/// The command a menu label runs under its key-command name (None: not a routed label).
pub fn route(label: &str) -> Option<&'static str> {
    Some(match label {
        "Regions at Playhead" => "Split Regions/Events at Playhead Position",
        "Regions at Rounded Playhead" => "Split Regions/Events at Rounded Playhead Position",
        "Regions at Locators" => "Split Regions/Events at Locators or Marquee Selection",
        "Crop Outside Locators" => "Crop Regions/Cells Outside Locators/Playable Range or Marquee Selection",
        "Next Region" => "Select Next Region/Cell/Event",
        "Previous Region" => "Select Previous Region/Cell/Event",
        "Join per Tracks" => "Join Regions per Tracks / Fill Cell",
        "Show Region Inspector Float" => "Region Inspector Float",
        "Name Track by Region/Cell Name" => "Name Tracks by Region/Cell Name",
        "Color Track by Region/Cell Color" => "Color Tracks by Region/Cell Color",
        // (the Tool menu's letters: the Score's tools, scoreattr.rs)
        "Layout Tool" => "Set Layout Tool",
        "Voice Separation Tool" => "Set Voice Separation Tool",
        "Resize Tool" => "Set Resize Tool",
        "Camera Tool" => "Set Camera Tool",
        _ => return None,
    })
}

/// The Tracks area's Drag mode a short menu label names.
/// ("Overlap" / "No Overlap" aren't: the Record menu has an Overlap too.)
pub fn drag_mode(label: &str) -> Option<lg_core::regions::DragMode> {
    if matches!(label, "Overlap" | "No Overlap") {
        return None;
    }
    lg_core::regions::DragMode::ALL.into_iter().find(|m| m.name() == label)
}

/// Runs a routed or own menu label. False when it isn't one of them.
pub fn command(app: &mut App, ctx: &egui::Context, name: &str) -> bool {
    if let Some(to) = route(name) {
        app.command(ctx, to);
        return true;
    }
    if let Some(m) = drag_mode(name) {
        app.arr.drag = m;
        return true;
    }
    match name {
        "Show Event Float" => {
            crate::evfloat::open(ctx);
            true
        }
        "Show Audio File in Finder" => show_in_files(app),
        "Events at Playhead" | "Events at Rounded Playhead" | "Events at Locators" | "Event Start to Playhead" | "Event End to Playhead" => crate::evlist::playhead_command(app, ctx, name),
        _ => false,
    }
}

/// Show Audio File in Finder: the system file manager opens at the selected audio region's file.
fn show_in_files(app: &mut App) -> bool {
    let Some(f) = app.selected_region.and_then(|(t, r)| app.project.as_ref()?.tracks.get(t)?.regions.get(r)?.audio.as_ref().map(|a| a.file.clone())) else {
        app.tell("Select an audio region first");
        return true;
    };
    let dir = f.parent().map(std::path::Path::to_path_buf).unwrap_or_default();
    // (never from checks, tests and snapshots: it opens a window on the desktop)
    if app.automated || cfg!(test) {
        app.tell(format!("Show in Files: {}", f.display()));
        return true;
    }
    // (the file selected where the file manager can: org.freedesktop.FileManager1, else its folder)
    let uri = format!("file://{}", f.display());
    let shown = std::process::Command::new("dbus-send")
        .args(["--session", "--dest=org.freedesktop.FileManager1", "--type=method_call", "/org/freedesktop/FileManager1", "org.freedesktop.FileManager1.ShowItems", &format!("array:string:{uri}"), "string:"])
        .stdin(std::process::Stdio::null())
        .status()
        .is_ok_and(|s| s.success());
    if !shown {
        let _ = std::process::Command::new("xdg-open").arg(dir).stdin(std::process::Stdio::null()).spawn();
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn menu_labels_route_to_running_commands() {
        assert_eq!(route("Regions at Playhead"), Some("Split Regions/Events at Playhead Position"));
        assert_eq!(drag_mode("Shuffle R"), Some(lg_core::regions::DragMode::ShuffleR));
        assert_eq!(drag_mode("X-Fade"), Some(lg_core::regions::DragMode::XFade));
        assert!(COMMANDS.iter().all(|c| route(c).is_some() || drag_mode(c).is_some() || ["Show Event Float", "Show Audio File in Finder", "Events at Playhead", "Events at Rounded Playhead", "Events at Locators", "Event Start to Playhead", "Event End to Playhead"].contains(c)));
        // a routed split really splits (one undo step)
        let mut app = crate::tm::test_app();
        let ctx = egui::Context::default();
        let (t, r) = app.project.as_ref().unwrap().tracks.iter().enumerate().find_map(|(t, tr)| tr.regions.iter().position(|g| g.length > 3840 && g.audio.is_none()).map(|r| (t, r))).unwrap();
        let rg = app.project.as_ref().unwrap().tracks[t].regions[r].clone();
        app.selected_region = Some((t, r));
        app.selected_regions = vec![(t, r)];
        app.selected_track = Some(t);
        app.locate((rg.start + 1920) as f64);
        let n = app.project.as_ref().unwrap().tracks[t].regions.len();
        let undo = app.undo.len();
        assert!(command(&mut app, &ctx, "Regions at Playhead"));
        assert_eq!(app.project.as_ref().unwrap().tracks[t].regions.len(), n + 1);
        assert_eq!(app.undo.len(), undo + 1);
        assert!(command(&mut app, &ctx, "Shuffle L"));
        assert_eq!(app.arr.drag, lg_core::regions::DragMode::ShuffleL);
    }

    /// Lists the menu items (menu bar and local menus) that still reach the generic "isn't
    /// available yet" fall-through: LG_UNHANDLED_OUT=<file> cargo test … -- --ignored menu_fall_through
    #[test]
    #[ignore]
    fn menu_fall_through() {
        let Some(out) = std::env::var_os("LG_UNHANDLED_OUT") else { return };
        let data = [include_str!("../data/menus.txt"), include_str!("../data/local-menus.txt")];
        let mut labels: Vec<String> = Vec::new();
        for text in data {
            let lines: Vec<&str> = text.lines().filter(|l| !l.trim().is_empty() && !l.starts_with('#') && !l.starts_with("===") && l.trim() != "---").collect();
            for (i, l) in lines.iter().enumerate() {
                let depth = l.len() - l.trim_start_matches(' ').len();
                let next = lines.get(i + 1).map_or(0, |n| n.len() - n.trim_start_matches(' ').len());
                if next > depth {
                    continue;
                }
                let mut s = l.trim().to_string();
                if let Some(k) = s.rfind(" [").filter(|_| s.ends_with(']')) {
                    s.truncate(k);
                }
                let s = s.replace("(disabled)", "").trim().trim_end_matches(" ▸").trim_start_matches("✓ ").trim().to_string();
                if !s.is_empty() && !labels.contains(&s) {
                    labels.push(s);
                }
            }
        }
        let ctx = egui::Context::default();
        let mut app = crate::tm::test_app();
        app.automated = true;
        let mut left = Vec::new();
        let mut greyed = Vec::new();
        let mut panics = Vec::new();
        let sel = app.project.as_ref().and_then(|p| p.tracks.iter().enumerate().find_map(|(t, tr)| tr.regions.iter().position(|g| g.audio.is_none()).map(|r| (t, r))));
        std::panic::set_hook(Box::new(|_| {}));
        for l in &labels {
            if l.starts_with("Quit") || l == "Close" || l.starts_with("Close ") || l.starts_with("<") {
                continue;
            }
            // (a greyed-out item can't be chosen: it never reaches the fall-through)
            if !crate::menus::enabled(&app, l) {
                greyed.push(l.clone());
                continue;
            }
            app.message = None;
            app.selected_region = sel;
            app.selected_regions = sel.into_iter().collect();
            app.selected_track = sel.map(|x| x.0).or(Some(0));
            let ok = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| app.command(&ctx, l))).is_ok();
            if !ok {
                panics.push(l.clone());
                app = crate::tm::test_app();
                app.automated = true;
                continue;
            }
            if app.message.as_ref().is_some_and(|m| m.0 == format!("“{l}” isn't available yet")) {
                left.push(l.clone());
            }
        }
        let _ = std::panic::take_hook();
        if !panics.is_empty() {
            left.push(format!("# panicked in the probe: {}", panics.join(" | ")));
        }
        left.insert(0, format!("# {} enabled menu items reach the fall-through (demo song, a MIDI region selected); {} more are greyed out (not implemented), listed after the blank line", left.len(), greyed.len()));
        left.push(String::new());
        left.push("# greyed out:".into());
        left.extend(greyed);
        std::fs::write(out, left.join("\n") + "\n").unwrap();
    }
}
