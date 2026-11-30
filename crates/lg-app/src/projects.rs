//! Several projects open at once, as Logic's: opening a project while another is open can keep the
//! current one open beside it (Settings ▸ General ▸ Project Handling ▸ When Opening a Project, or
//! Don't Close in the question). Every open project keeps all of its state (tracks, mixer, undo,
//! selections, views); the one in front plays. The open projects are listed at the bottom of the
//! Window menu (✓ the active one); Select Previous / Next Project and Select Project 1-20 switch
//! between them (Project 1 is the last one opened). Closing a project brings the next open one to
//! the front. The clipboards belong to the app, so regions, notes and plug-in settings copied in
//! one project paste into another.

use std::cell::RefCell;
use std::path::Path;

use crate::app::App;

pub const COMMANDS: &[&str] = &[
    "Select Previous Project",
    "Select Next Project",
    "Select Project 1",
    "Select Project 2",
    "Select Project 3",
    "Select Project 4",
    "Select Project 5",
    "Select Project 6",
    "Select Project 7",
    "Select Project 8",
    "Select Project 9",
    "Select Project 10",
    "Select Project 11",
    "Select Project 12",
    "Select Project 13",
    "Select Project 14",
    "Select Project 15",
    "Select Project 16",
    "Select Project 17",
    "Select Project 18",
    "Select Project 19",
    "Select Project 20",
];

/// Logic's limit for the Select Project n key commands.
pub const MAX: usize = 20;

struct Parked {
    /// When it was opened (larger = later).
    seq: u64,
    app: Box<App>,
}

#[derive(Default)]
struct Open {
    /// The project in front: when it was opened.
    active: u64,
    next: u64,
    parked: Vec<Parked>,
}

thread_local! {
    static OPEN: RefCell<Open> = RefCell::new(Open::default());
}

/// Runs `f` on every open project behind the one in front (renamed / moved audio files: their
/// regions follow in every open project, as Logic's).
pub fn for_each_parked(mut f: impl FnMut(&mut App)) {
    OPEN.with(|o| {
        for p in o.borrow_mut().parked.iter_mut() {
            f(&mut p.app);
        }
    });
}

/// How many projects are open (the one in front included).
pub fn count() -> usize {
    OPEN.with(|o| o.borrow().parked.len()) + 1
}

/// The app-wide parts of an App (the window, the engine and audio device, Settings, key
/// commands, MIDI inputs, clipboards): they stay with the window when the project in front
/// changes.
fn swap_globals(a: &mut App, b: &mut App) {
    use std::mem::swap;
    swap(&mut a.look, &mut b.look);
    swap(&mut a.buttons, &mut b.buttons);
    swap(&mut a.menu_bar_width, &mut b.menu_bar_width);
    swap(&mut a.title_press_at, &mut b.title_press_at);
    swap(&mut a.corner, &mut b.corner);
    swap(&mut a.engine, &mut b.engine);
    swap(&mut a.output, &mut b.output);
    swap(&mut a.ctx, &mut b.ctx);
    swap(&mut a.logic_settings, &mut b.logic_settings);
    swap(&mut a.keycmds, &mut b.keycmds);
    swap(&mut a.settings_tab, &mut b.settings_tab);
    swap(&mut a.settings_sub, &mut b.settings_sub);
    swap(&mut a.show_settings, &mut b.show_settings);
    swap(&mut a.show_about, &mut b.show_about);
    swap(&mut a.live, &mut b.live);
    swap(&mut a.presets, &mut b.presets);
    swap(&mut a.soundfont_mode, &mut b.soundfont_mode);
    swap(&mut a.automated, &mut b.automated);
    swap(&mut a.clipboard, &mut b.clipboard);
    swap(&mut a.region_clip, &mut b.region_clip);
    swap(&mut a.plugin_clipboard, &mut b.plugin_clipboard);
    swap(&mut a.bars, &mut b.bars);
    swap(&mut a.message, &mut b.message);
    swap(&mut a.pointer, &mut b.pointer);
}

/// Puts the project in front aside and leaves an empty app in its place (the window's parts
/// carried over).
fn park(app: &mut App) {
    app.stop();
    let out = crate::audio::Output::silent(app.engine.clone());
    let mut other = Box::new(App::build(app.ctx.clone(), app.look.clone(), app.engine.clone(), out, Vec::new(), app.automated));
    std::mem::swap(app, &mut *other);
    swap_globals(app, &mut other);
    OPEN.with(|o| {
        let mut o = o.borrow_mut();
        let seq = o.active;
        o.parked.push(Parked { seq, app: other });
        o.next = o.next.max(seq) + 1;
        o.active = o.next;
    });
}

/// Opens `p` beside the project in front (which stays open).
pub fn open_beside(app: &mut App, p: &Path) -> bool {
    if app.project.is_none() {
        return false;
    }
    park(app);
    crate::settings11::open_direct(app, p);
    if app.project.is_none() {
        // (couldn't open: back to the one that was in front)
        let last = OPEN.with(|o| o.borrow().parked.last().map(|q| q.seq));
        if let Some(seq) = last {
            bring(app, seq, true);
        }
        return false;
    }
    app.tell(format!("Opened {} — {} projects open", app.project_title(), count()));
    true
}

/// Brings the parked project `seq` to the front; the one in front is parked, or dropped when
/// `drop_current` (closing it).
fn bring(app: &mut App, seq: u64, drop_current: bool) -> bool {
    let Some(mut other) = OPEN.with(|o| {
        let mut o = o.borrow_mut();
        let i = o.parked.iter().position(|q| q.seq == seq)?;
        Some(o.parked.remove(i).app)
    }) else {
        return false;
    };
    app.stop();
    std::mem::swap(app, &mut *other);
    swap_globals(app, &mut other);
    OPEN.with(|o| {
        let mut o = o.borrow_mut();
        let cur = o.active;
        if !drop_current {
            o.parked.push(Parked { seq: cur, app: other });
        }
        o.active = seq;
    });
    app.load_engine();
    app.ctx.request_repaint();
    true
}

/// The open projects, last opened first: (when opened, title, in front).
pub fn list(app: &App) -> Vec<(u64, String, bool)> {
    OPEN.with(|o| {
        let o = o.borrow();
        let mut v: Vec<(u64, String, bool)> = o.parked.iter().map(|q| (q.seq, q.app.project_title(), false)).collect();
        v.push((o.active, app.project_title(), true));
        v.sort_by_key(|x| std::cmp::Reverse(x.0));
        v
    })
}

/// Switches to the project at `k` (0 = Project 1, the last opened).
pub fn select(app: &mut App, k: usize) -> bool {
    let l = list(app);
    let Some(&(seq, _, front)) = l.get(k) else { return false };
    front || bring(app, seq, false)
}

/// Select Next / Previous Project: through the list, wrapping.
pub fn step(app: &mut App, by: isize) -> bool {
    let l = list(app);
    if l.len() < 2 {
        return false;
    }
    let i = l.iter().position(|x| x.2).unwrap_or(0) as isize;
    let n = l.len() as isize;
    select(app, ((i + by).rem_euclid(n)) as usize)
}

/// Close Project with other projects open: the next one comes to the front.
pub fn close(app: &mut App) -> bool {
    let l = list(app);
    if l.len() < 2 {
        return false;
    }
    let i = l.iter().position(|x| x.2).unwrap_or(0);
    let to = if i + 1 < l.len() { l[i + 1].0 } else { l[i - 1].0 };
    crate::audioedit::project_closed(app);
    bring(app, to, true)
}

pub fn command(app: &mut App, name: &str) -> bool {
    match name {
        "Select Next Project" => {
            step(app, 1);
            true
        }
        "Select Previous Project" => {
            step(app, -1);
            true
        }
        "Close Project" => close(app),
        _ => match name.strip_prefix("Select Project ").and_then(|n| n.parse::<usize>().ok()) {
            Some(n) if (1..=MAX).contains(&n) => {
                select(app, n - 1);
                true
            }
            _ => false,
        },
    }
}

/// The Window menu's list of open projects (the project's window item): one line per project,
/// ✓ the one in front; choosing one brings it to the front.
pub fn menu_ui(app: &mut App, ui: &mut egui::Ui) {
    let l = list(app);
    let mut pick = None;
    for (k, (_, title, front)) in l.iter().enumerate() {
        let text = format!("{}{} - Tracks", if *front { "✓ " } else { "   " }, title);
        if ui.add_enabled(!front, egui::Button::new(text)).clicked() {
            pick = Some(k);
            ui.close();
        }
    }
    if let Some(k) = pick {
        select(app, k);
    }
}

/// Tests: forget the open projects (each test thread starts with one).
#[cfg(test)]
pub fn reset() {
    OPEN.with(|o| *o.borrow_mut() = Open::default());
}

#[cfg(test)]
mod tests {
    use super::*;

    fn named(app: &mut App, n: &str) {
        app.project.as_mut().unwrap().name = n.into();
    }

    fn names(app: &App) -> Vec<String> {
        list(app).into_iter().map(|x| x.1).collect()
    }

    /// Opens another project beside (as open_beside does, without a file).
    fn open_demo(app: &mut App, n: &str) {
        park(app);
        app.set_project(crate::demo::song(), true);
        named(app, n);
    }

    #[test]
    fn several_projects_switch_and_keep_their_state() {
        reset();
        let mut app = crate::tm::test_app();
        named(&mut app, "A");
        app.cycle = (0, 3840 * 7);
        app.dirty = true;
        open_demo(&mut app, "B");
        open_demo(&mut app, "C");
        assert_eq!(count(), 3);
        // (last opened first, ✓ the one in front)
        assert_eq!(names(&app), vec!["C (demo)", "B (demo)", "A (demo)"]);
        assert!(list(&app)[0].2);
        // Select Project 3 = A, the first opened: its state came back
        assert!(command(&mut app, "Select Project 3"));
        assert_eq!(app.project.as_ref().unwrap().name, "A");
        assert_eq!(app.cycle, (0, 3840 * 7));
        assert!(app.dirty);
        assert_eq!(count(), 3);
        // Next wraps around to Project 1, Previous goes back
        command(&mut app, "Select Next Project");
        assert_eq!(app.project.as_ref().unwrap().name, "C");
        command(&mut app, "Select Previous Project");
        assert_eq!(app.project.as_ref().unwrap().name, "A");
        // (no Project 4)
        command(&mut app, "Select Project 4");
        assert_eq!(app.project.as_ref().unwrap().name, "A");
    }

    #[test]
    fn closing_brings_the_next_project_forward() {
        reset();
        let mut app = crate::tm::test_app();
        named(&mut app, "A");
        assert!(!close(&mut app), "the only project closes as before");
        open_demo(&mut app, "B");
        assert!(command(&mut app, "Close Project"));
        assert_eq!(app.project.as_ref().unwrap().name, "A");
        assert_eq!(count(), 1);
    }

    #[test]
    fn clipboards_and_settings_stay_with_the_window() {
        reset();
        let mut app = crate::tm::test_app();
        named(&mut app, "A");
        let r = app.project.as_ref().unwrap().tracks.iter().flat_map(|t| t.regions.first()).next().cloned();
        app.clipboard = r.clone();
        app.settings_tab = "Audio".into();
        open_demo(&mut app, "B");
        assert_eq!(app.clipboard.as_ref().map(|r| r.name.clone()), r.as_ref().map(|r| r.name.clone()));
        assert_eq!(app.settings_tab, "Audio");
        app.plugin_clipboard = Some(vec![0.5]);
        command(&mut app, "Select Project 2");
        assert_eq!(app.project.as_ref().unwrap().name, "A");
        assert_eq!(app.plugin_clipboard, Some(vec![0.5]));
    }
}
