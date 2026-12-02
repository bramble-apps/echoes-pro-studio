//! Settings ▸ General ▸ Editing ▸ Right Mouse Button: Opens Shortcut Menu (the default), Opens
//! Tool Menu (a right-click shows the Tool menu with the Pointer tool under the pointer; a
//! tool's key picks it), Opens Tool and Shortcut Menu (the tools above the shortcut menu's
//! items), Is Assignable to a Tool (a third, Right-click Tool menu beside the Left-click and
//! Ctrl-click ones; a right-click or right-drag in the Tracks area works with that tool instead of
//! opening a menu). With Opens Tool Menu, a right double-click puts the Pointer tool back.

use std::cell::RefCell;
use std::sync::atomic::{AtomicBool, Ordering};

use crate::app::App;
use crate::edit::Tool;

/// Is Assignable to a Tool is the setting (for the Tracks area's bar width, barfit.rs).
pub static ASSIGNABLE: AtomicBool = AtomicBool::new(false);

/// From Settings (prefs::sync_statics).
pub fn sync(v: &crate::settings::Values) {
    ASSIGNABLE.store(parse(&v.get(KEY)) == Rmb::Assignable, Ordering::Relaxed);
}

/// The Right-click tool (Is Assignable to a Tool) and a right-button gesture in progress.
#[derive(Clone, Debug)]
pub struct State {
    pub right_tool: Tool,
    /// The right button is down on the Tracks area: the left tool is swapped out until it's up.
    held: bool,
    /// Released: the tools are swapped back before the next frame.
    restore: bool,
}

impl Default for State {
    fn default() -> Self {
        State { right_tool: Tool::Pointer, held: false, restore: false }
    }
}

thread_local! {
    /// The tool places' rects drawn this frame and the last one.
    static RECTS: RefCell<(Vec<egui::Rect>, Vec<egui::Rect>)> = const { RefCell::new((Vec::new(), Vec::new())) };
}

/// A Tracks-area place drawn this frame (from menus::context_menu).
pub fn note(place: &str, r: egui::Rect) {
    if place.starts_with("region") || place.starts_with("tracks-area") {
        RECTS.with(|x| x.borrow_mut().0.push(r));
    }
}

fn over_tracks(p: egui::Pos2) -> bool {
    RECTS.with(|x| x.borrow().1.iter().any(|r| r.contains(p)))
}

/// Before each frame (eframe's raw input hook): with Is Assignable to a Tool, a right-button
/// press over the Tracks area becomes a left-button one worked with the Right-click tool, until
/// the button is released.
pub fn raw_input(app: &mut App, raw: &mut egui::RawInput) {
    RECTS.with(|x| {
        let mut x = x.borrow_mut();
        x.1 = std::mem::take(&mut x.0);
    });
    if app.rmb.restore {
        app.rmb.restore = false;
        std::mem::swap(&mut app.tool, &mut app.rmb.right_tool);
    }
    if !(app.rmb.held || parse(&app.logic_settings.get(KEY)) == Rmb::Assignable) {
        return;
    }
    for e in raw.events.iter_mut() {
        match e {
            egui::Event::PointerButton { pos, button, pressed, .. } if *button == egui::PointerButton::Secondary => {
                if *pressed && !app.rmb.held && over_tracks(*pos) {
                    app.rmb.held = true;
                    std::mem::swap(&mut app.tool, &mut app.rmb.right_tool);
                    *button = egui::PointerButton::Primary;
                } else if !*pressed && app.rmb.held {
                    app.rmb.held = false;
                    app.rmb.restore = true;
                    *button = egui::PointerButton::Primary;
                }
            }
            _ => {}
        }
    }
}

/// Opens Tool Menu: a right double-click on a tool place puts the Pointer tool back (the
/// Tracks area's, or the Piano Roll's).
pub fn tool_menu_click(app: &mut App, resp: &egui::Response, place: &str) {
    if resp.double_clicked_by(egui::PointerButton::Secondary) {
        if place.starts_with("pianoroll") {
            app.roll_tool = Tool::Pointer;
        } else {
            app.tool = Tool::Pointer;
        }
        app.tool_menu_open = false;
    } else if resp.secondary_clicked() {
        app.tool_menu_open = true;
    }
}

pub const COMMANDS: &[&str] = &[];

pub const KEY: &str = "General / Editing / Right Mouse Button:";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Rmb {
    Assignable,
    ToolMenu,
    Shortcut,
    ToolAndShortcut,
}

pub fn parse(s: &str) -> Rmb {
    match s {
        "Is Assignable to a Tool" => Rmb::Assignable,
        "Opens Tool Menu" => Rmb::ToolMenu,
        "Opens Tool and Shortcut Menu" => Rmb::ToolAndShortcut,
        _ => Rmb::Shortcut,
    }
}

/// Where tools apply (the Tracks area's lanes and regions, the Piano Roll).
pub fn tool_place(place: &str) -> bool {
    place.starts_with("region") || place.starts_with("tracks-area") || (place.starts_with("pianoroll") && place != "pianoroll-keyboard")
}

/// The setting for a right-click at `place`.
pub fn mode(app: &App, place: &str) -> Rmb {
    if tool_place(place) { parse(&app.logic_settings.get(KEY)) } else { Rmb::Shortcut }
}

/// The tool a key typed in the open Tool menu picks ("T", "P" …; single letters only).
#[cfg_attr(not(test), allow(dead_code))]
pub fn tool_for_key<T: Copy>(tools: &[T], key_of: impl Fn(T) -> &'static str, typed: &str) -> Option<T> {
    tools.iter().copied().find(|t| key_of(*t).eq_ignore_ascii_case(typed))
}

/// Opens Tool and Shortcut Menu: the tools, above the shortcut menu's items.
pub fn tools_section(app: &mut App, ui: &mut egui::Ui, roll: bool) {
    use crate::edit::Tool;
    let tools: &[Tool] = if roll { &Tool::PIANO_ROLL } else { &Tool::TRACKS };
    let cur = if roll { app.roll_tool } else { app.tool };
    if let Some(t) = crate::rolltools::menu_rows(ui, tools, cur) {
        if roll {
            app.roll_tool = t;
        } else {
            app.tool = t;
        }
        ui.close();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn modes_and_keys() {
        assert_eq!(parse("Opens Tool Menu"), Rmb::ToolMenu);
        assert_eq!(parse("Opens Shortcut Menu"), Rmb::Shortcut);
        assert_eq!(parse("Opens Tool and Shortcut Menu"), Rmb::ToolAndShortcut);
        assert!(tool_place("region-midi") && tool_place("pianoroll-note") && !tool_place("track-header"));
        let tools = [crate::edit::Tool::Pointer, crate::edit::Tool::Pencil, crate::edit::Tool::Eraser];
        assert_eq!(tool_for_key(&tools, |t| t.key(), "p"), Some(crate::edit::Tool::Pencil));
        assert_eq!(tool_for_key(&tools, |t| t.key(), "q"), None);
    }

    fn right(pressed: bool) -> egui::Event {
        egui::Event::PointerButton { pos: egui::pos2(50.0, 50.0), button: egui::PointerButton::Secondary, pressed, modifiers: Default::default() }
    }

    fn button(raw: &egui::RawInput) -> egui::PointerButton {
        match raw.events[0] {
            egui::Event::PointerButton { button, .. } => button,
            _ => unreachable!(),
        }
    }

    #[test]
    fn right_click_tool_works_in_the_tracks_area() {
        let mut app = crate::tm::test_app();
        app.tool = Tool::Pointer;
        app.rmb.right_tool = Tool::Eraser;
        app.logic_settings.0.insert(KEY.to_string(), "Is Assignable to a Tool".to_string());
        // (the Tracks area drawn last frame)
        note("tracks-area", egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(100.0, 100.0)));
        let mut raw = egui::RawInput { events: vec![right(true)], ..Default::default() };
        raw_input(&mut app, &mut raw);
        // the press is the Right-click tool's, as a left-button press
        assert_eq!(button(&raw), egui::PointerButton::Primary);
        assert_eq!(app.tool, Tool::Eraser);
        note("tracks-area", egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(100.0, 100.0)));
        let mut raw = egui::RawInput { events: vec![right(false)], ..Default::default() };
        raw_input(&mut app, &mut raw);
        assert_eq!(button(&raw), egui::PointerButton::Primary);
        assert_eq!(app.tool, Tool::Eraser, "until the frame with the release has run");
        raw_input(&mut app, &mut egui::RawInput::default());
        assert_eq!((app.tool, app.rmb.right_tool), (Tool::Pointer, Tool::Eraser));
        // outside the Tracks area (a track header): still the shortcut menu's right-click
        let mut raw = egui::RawInput { events: vec![right(true)], ..Default::default() };
        raw_input(&mut app, &mut raw);
        assert_eq!(button(&raw), egui::PointerButton::Secondary);
    }
}
