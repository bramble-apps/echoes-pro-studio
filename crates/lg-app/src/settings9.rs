//! Settings, key commands and Score insertion (studio-settings9): small behaviours from the
//! guide's "Settings, project settings, and key commands" and "Create a musical score".

use crate::app::App;
use std::sync::atomic::{AtomicU8, Ordering};

pub const COMMANDS: &[&str] = &["Unpack Take Cell to Existing Scenes", "Unpack Take Cell to New Scenes", "Add to Tracks…", "Preview", "Sustain inserted notes", "Scan for Selected Models", "Add Selected Models"];

/// Scan (1) / Add (2) asked for by key command; the Install window takes it on its next frame.
static INSTALL_CMD: AtomicU8 = AtomicU8::new(0);

/// The Install window's pending key command: (scan, add).
pub fn take_install_cmd() -> (bool, bool) {
    let c = INSTALL_CMD.swap(0, Ordering::Relaxed);
    (c == 1, c == 2)
}

pub fn command(app: &mut App, name: &str) -> bool {
    match name {
        // Live Loops: the selected take cell's other takes go to cells of their own, in new
        // scenes or the next empty cells of the scenes there are
        "Unpack Take Cell to Existing Scenes" | "Unpack Take Cell to New Scenes" => {
            let Some(key) = app.live_loops.selected.iter().next().copied() else { return false };
            crate::celltakes::unpack(app, key, if name.ends_with("New Scenes") { 0 } else { 1 })
        }
        // Project Audio: the selected files go to the Tracks area at the playhead (asking how)
        "Add to Tracks…" | "Preview" if !project_audio_shown(app) => false,
        "Add to Tracks…" => {
            let items: Vec<crate::browser::DragItem> = app.pa.selected.iter().map(|f| crate::browser::DragItem::File(f.clone(), None)).collect();
            if items.is_empty() {
                return false;
            }
            let at = app.position().max(0.0) as u32;
            app.br.multi_drop = Some(crate::browser::MultiDrop { items, at, choice: 0, stems: false });
            true
        }
        // Project Audio: plays or stops the selected file or region
        "Preview" => crate::projaudio::preview_selected(app),
        "Sustain inserted notes" => {
            let ctx = app.ctx.clone();
            crate::stepinput::sustain(app, &ctx)
        }
        "Scan for Selected Models" | "Add Selected Models" => {
            if !app.hub.surf.install_open {
                return false;
            }
            INSTALL_CMD.store(if name.starts_with("Scan") { 1 } else { 2 }, Ordering::Relaxed);
            app.ctx.request_repaint();
            true
        }
        _ => false,
    }
}

/// Project Audio is showing (its window, or the Browsers' Project tab).
fn project_audio_shown(app: &App) -> bool {
    app.pa.window || (app.right_pane == Some(crate::app::RightPane::Files) && app.pf_tab == 0)
}

pub const SELECTION_COLOR: &str = "Score /  / Show region selection in color";
const REGION_COLOR: &str = "View / Tracks / Region Color:";

/// Settings ▸ Score ▸ Show region selection in color: the staff lines of the selected MIDI
/// regions drawn in colour over the black ones (off: every staff stays black).
pub fn selection_lines(app: &App, p: &egui::Painter, t: usize, y: f32, width: f32, x_of: &dyn Fn(f32) -> f32, x0: f32, x1: f32) {
    if app.logic_settings.get(SELECTION_COLOR) == "0" {
        return;
    }
    let Some(tr) = app.project.as_ref().and_then(|p| p.tracks.get(t)) else { return };
    for (a, b) in selected_spans(&app.selected_regions, t, &|r| tr.regions.get(r).filter(|r| r.audio.is_none()).map(|r| (r.start, r.start + r.length))) {
        let (xa, xb) = (x_of(a as f32).max(x0), x_of(b as f32).min(x1));
        if xb > xa {
            p.hline(xa..=xb, y, egui::Stroke::new(width, egui::Color32::from_rgb(0x1f, 0x5f, 0xd8)));
        }
    }
}

/// The tick spans of track `t`'s selected regions.
fn selected_spans(sel: &[(usize, usize)], t: usize, span: &dyn Fn(usize) -> Option<(u32, u32)>) -> Vec<(u32, u32)> {
    sel.iter().filter(|x| x.0 == t).filter_map(|x| span(x.1)).collect()
}

/// The other tracks an item inserted with Shift held also goes to: those of the selected
/// regions, without the one under the pointer (each once).
pub fn multi_targets(sel: &[(usize, usize)], t: usize, shift: bool, event_based: bool) -> Vec<usize> {
    let mut v: Vec<usize> = Vec::new();
    if shift && event_based {
        for &(st, _) in sel {
            if st != t && !v.contains(&st) {
                v.push(st);
            }
        }
    }
    v
}

/// The help tag line while placing an item that will go to several regions.
pub fn multi_tag(app: &App, t: usize, event_based: bool) -> Option<(String, String)> {
    let shift = app.ctx.input(|i| i.modifiers.shift);
    let n = multi_targets(&app.selected_regions, t, shift, event_based).len();
    (n > 0).then(|| ("Insert into:".to_string(), format!("{} regions", n + 1)))
}

/// Settings ▸ Movie ▸ Movie to Project: the movie's start fine-tuned in quarter frames
/// (seconds; positive: the movie plays later).
pub fn movie_offset(v: &crate::settings::Values, fps: f64) -> f64 {
    v.get("Movie /  / Movie to Project:").trim().parse::<f64>().unwrap_or(0.0) / (4.0 * fps.max(1.0))
}

/// Settings ▸ Movie ▸ Cache Resolution: the height of the Movie track's cached thumbnails.
pub fn thumb_height(resolution: &str) -> usize {
    match resolution {
        "Low" => 36,
        "High" => 108,
        _ => 54,
    }
}

/// Settings ▸ Movie ▸ Maximum Cache Size (MB): how many thumbnails of `bytes` each are kept.
pub fn thumb_cap(mb: &str, bytes: usize) -> usize {
    let mb = mb.trim().parse::<f64>().unwrap_or(40.0).max(1.0);
    ((mb * 1_000_000.0) as usize / bytes.max(1)).max(8)
}

/// The key farthest from `k` (the cached thumbnail dropped first).
pub fn farthest(keys: impl Iterator<Item = i64>, k: i64) -> Option<i64> {
    keys.filter(|x| *x != k).max_by_key(|x| (x - k).abs())
}

/// The movie time `t` lies in the movie region (its Region Borders, else the whole movie).
pub fn in_borders(t: f64, borders: Option<(f64, f64)>, duration: f64) -> bool {
    let (a, b) = borders.unwrap_or((0.0, duration));
    t >= a.max(0.0) && t <= b.min(duration)
}

/// Region Borders Start / End typed (movie seconds): kept inside the movie and at least
/// `min` apart, the other border staying.
pub fn set_border((a, b): (f64, f64), start: bool, v: f64, duration: f64, min: f64) -> (f64, f64) {
    if start { (v.clamp(0.0, (b - min).max(0.0)), b) } else { (a, v.clamp((a + min).min(duration), duration)) }
}

/// Where Copy movie file into project puts the movie: the project package's Media ▸ Movie
/// Files folder. None when the project isn't a package folder or the movie is in it already.
pub fn movie_dest(project: &std::path::Path, movie: &std::path::Path) -> Option<std::path::PathBuf> {
    if !project.is_dir() || movie.starts_with(project) {
        return None;
    }
    Some(project.join("Media").join("Movie Files").join(movie.file_name()?))
}

/// Project Settings ▸ Assets ▸ Copy movie file into project, at a save: the movie is copied
/// into the project and used from there.
pub fn copy_movie(app: &mut App) {
    if !app.proj.on("Assets /  / Copy movie file into project") {
        return;
    }
    let Some(project) = app.project.as_ref().map(|p| p.path.clone()) else { return };
    let Some(movie) = app.hub.movie.path.clone() else { return };
    let Some(dest) = movie_dest(&project, &movie) else { return };
    let copied = dest.parent().is_some_and(|d| std::fs::create_dir_all(d).is_ok()) && (dest.exists() || std::fs::copy(&movie, &dest).is_ok());
    if copied {
        app.hub.movie.path = Some(dest);
    } else {
        app.tell("The movie could not be copied into the project");
    }
}

/// Project Settings rows that depend on Logic's Settings: Automatically colorize takes is
/// dimmed while Region Color is As Track Color.
pub fn proj_enabled(app: &App, key: &str) -> bool {
    key != "Recording / MIDI / Automatically colorize takes" || app.logic_settings.get(REGION_COLOR) != "As Track Color"
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shift_inserts_into_the_other_selected_regions() {
        let sel = [(0, 0), (2, 1), (2, 3), (4, 0)];
        assert_eq!(multi_targets(&sel, 0, true, true), vec![2, 4]);
        assert_eq!(multi_targets(&sel, 2, true, true), vec![0, 4]);
        assert!(multi_targets(&sel, 0, false, true).is_empty());
        // (note-attached symbols: accents, staccato, ornaments go to one region only)
        assert!(multi_targets(&sel, 0, true, false).is_empty());
    }

    #[test]
    fn selection_spans_and_setting() {
        let spans = selected_spans(&[(1, 0), (1, 2), (3, 0)], 1, &|r| (r != 2).then_some((r as u32 * 100, r as u32 * 100 + 50)));
        assert_eq!(spans, vec![(0, 50)]);
        let app = crate::tm::test_app();
        // on by default, as in Logic
        assert_ne!(app.logic_settings.get(SELECTION_COLOR), "0");
    }

    #[test]
    fn colorize_takes_dims_with_region_color_as_track_color() {
        let mut app = crate::tm::test_app();
        let k = "Recording / MIDI / Automatically colorize takes";
        app.logic_settings.0.insert(REGION_COLOR.into(), "Individual".into());
        assert!(proj_enabled(&app, k));
        app.logic_settings.0.insert(REGION_COLOR.into(), "As Track Color".into());
        assert!(!proj_enabled(&app, k));
        assert!(proj_enabled(&app, "Recording / General / Count-in:"));
    }

    #[test]
    fn movie_region_borders_and_offset() {
        assert!(in_borders(3.0, None, 10.0));
        assert!(!in_borders(11.0, None, 10.0));
        assert!(!in_borders(1.0, Some((2.0, 8.0)), 10.0));
        assert!(in_borders(5.0, Some((2.0, 8.0)), 10.0));
        assert!(!in_borders(9.0, Some((2.0, 8.0)), 10.0));
        assert_eq!(set_border((0.0, 10.0), true, 4.0, 10.0, 0.04), (4.0, 10.0));
        assert_eq!(set_border((4.0, 10.0), false, 2.0, 10.0, 0.04), (4.0, 4.04));
        assert_eq!(set_border((4.0, 10.0), false, 99.0, 10.0, 0.04), (4.0, 10.0));
        assert!(thumb_height("Low") < thumb_height("Medium") && thumb_height("Medium") < thumb_height("High"));
        assert_eq!(thumb_cap("40", 96 * 54 * 4), 40_000_000 / (96 * 54 * 4));
        assert_eq!(thumb_cap("1", 4_000_000), 8);
        assert_eq!(farthest([1, 5, 9, 30].into_iter(), 9), Some(30));
        assert_eq!(farthest([9].into_iter(), 9), None);
        let mut v = crate::settings::Values::default();
        assert_eq!(movie_offset(&v, 25.0), 0.0);
        v.0.insert("Movie /  / Movie to Project:".into(), "4".into());
        assert!((movie_offset(&v, 25.0) - 0.04).abs() < 1e-9);
    }

    #[test]
    fn movie_is_copied_into_the_project_package() {
        let dir = std::env::temp_dir().join(format!("st9-movie-{}", std::process::id()));
        let project = dir.join("Song.logicx");
        std::fs::create_dir_all(&project).unwrap();
        let movie = dir.join("clip.mp4");
        std::fs::write(&movie, b"movie").unwrap();
        let dest = movie_dest(&project, &movie).unwrap();
        assert_eq!(dest, project.join("Media/Movie Files/clip.mp4"));
        assert_eq!(movie_dest(&project, &dest), None);
        assert_eq!(movie_dest(&dir.join("none.logicx"), &movie), None);
        let mut app = crate::tm::test_app();
        if let Some(p) = app.project.as_mut() {
            p.path = project.clone();
        }
        app.hub.movie.path = Some(movie.clone());
        copy_movie(&mut app);
        assert_eq!(app.hub.movie.path, Some(movie.clone()), "off by default");
        app.proj.0.insert("Assets /  / Copy movie file into project".into(), "1".into());
        copy_movie(&mut app);
        assert_eq!(app.hub.movie.path, Some(dest.clone()));
        assert_eq!(std::fs::read(&dest).unwrap(), b"movie");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn install_commands_need_the_window() {
        let mut app = crate::tm::test_app();
        assert!(!command(&mut app, "Scan for Selected Models"));
        app.hub.surf.install_open = true;
        assert!(command(&mut app, "Add Selected Models"));
        assert_eq!(take_install_cmd(), (false, true));
        assert_eq!(take_install_cmd(), (false, false));
    }

    #[test]
    fn commands_without_a_selection_do_nothing() {
        let mut app = crate::tm::test_app();
        assert!(!command(&mut app, "Add to Tracks…"));
        assert!(!command(&mut app, "Unpack Take Cell to New Scenes"));
        assert!(!command(&mut app, "Preview"));
    }
}
