//! Help ▸ Bramble Studio Help: the user guide opens in the app, in its own window (not in a
//! browser): a search field, the topics down the left (Overview, then every area's key
//! commands) and the text on the right. Searching lists the key commands and topics that
//! match, each command with the key assigned to it in the key set in use.

use egui::{vec2, Context, Id, RichText, ScrollArea};

use crate::app::App;

pub const COMMANDS: &[&str] = &["Bramble Studio Help", "Show Detailed Help"];

const OVERVIEW: &str = include_str!("../../../README.md");
const COMMAND_LIST: &str = include_str!("../data/commands.txt");

/// What the window shows between frames.
#[derive(Clone, Default)]
struct State {
    open: bool,
    query: String,
    /// 0: Overview, then one topic per area of the key commands.
    topic: usize,
}

fn id() -> Id {
    Id::new("lg-help-window")
}

fn state(ctx: &Context) -> State {
    ctx.data(|d| d.get_temp::<State>(id())).unwrap_or_default()
}

fn put(ctx: &Context, s: State) {
    ctx.data_mut(|d| d.insert_temp(id(), s));
}

pub fn is_open(ctx: &Context) -> bool {
    state(ctx).open
}

/// Help ▸ Bramble Studio Help: opens (or brings back) the guide window.
pub fn command(ctx: &Context, name: &str) -> bool {
    if !COMMANDS.contains(&name) {
        return false;
    }
    let mut s = state(ctx);
    s.open = true;
    put(ctx, s);
    ctx.move_to_top(egui::LayerId::new(egui::Order::Middle, id()));
    true
}

/// The areas of the key commands, in order ("Global Commands", "Navigate", …).
pub fn areas() -> Vec<&'static str> {
    let mut v: Vec<&'static str> = Vec::new();
    for l in COMMAND_LIST.lines().skip(1) {
        if l.starts_with('#') {
            continue;
        }
        if let Some(a) = l.split('\t').next().filter(|a| !a.is_empty())
            && !v.contains(&a)
        {
            v.push(a);
        }
    }
    v
}

/// The commands of an area (name, default key).
pub fn commands_of(area: &str) -> Vec<(&'static str, &'static str)> {
    COMMAND_LIST
        .lines()
        .skip(1)
        .filter(|l| !l.starts_with('#'))
        .filter_map(|l| {
            let mut p = l.split('\t');
            let a = p.next()?;
            let c = p.next()?;
            (a == area).then(|| (c, p.next().unwrap_or("")))
        })
        .collect()
}

/// The search: commands (with their area) whose name has every word of the query.
pub fn search(query: &str) -> Vec<(&'static str, &'static str)> {
    let words: Vec<String> = query.split_whitespace().map(|w| w.to_lowercase()).collect();
    if words.is_empty() {
        return Vec::new();
    }
    COMMAND_LIST
        .lines()
        .skip(1)
        .filter(|l| !l.starts_with('#'))
        .filter_map(|l| {
            let mut p = l.split('\t');
            let a = p.next()?;
            let c = p.next()?;
            let low = c.to_lowercase();
            words.iter().all(|w| low.contains(w.as_str())).then_some((a, c))
        })
        .collect()
}

/// The open Help window (each frame).
pub fn window(app: &mut App, ctx: &Context) {
    let mut s = state(ctx);
    if !s.open {
        return;
    }
    let areas = areas();
    let mut open = true;
    egui::Window::new("Bramble Studio Help").id(id()).open(&mut open).resizable(true).collapsible(false).default_size(vec2(720.0, 480.0)).min_size(vec2(420.0, 240.0)).show(ctx, |ui| {
        ui.horizontal(|ui| {
            ui.label("Search:");
            ui.add(egui::TextEdit::singleline(&mut s.query).desired_width(260.0).hint_text("a command or a word"));
            if !s.query.is_empty() && ui.small_button("Clear").clicked() {
                s.query.clear();
            }
        });
        ui.separator();
        let hits = search(&s.query);
        ui.horizontal_top(|ui| {
            ui.vertical(|ui| {
                ui.set_width(170.0);
                ScrollArea::vertical().id_salt("help-topics").show(ui, |ui| {
                    if ui.selectable_label(s.topic == 0, "Overview").clicked() {
                        s.topic = 0;
                        s.query.clear();
                    }
                    for (i, a) in areas.iter().enumerate() {
                        if ui.selectable_label(s.topic == i + 1, format!("Key Commands: {a}")).clicked() {
                            s.topic = i + 1;
                            s.query.clear();
                        }
                    }
                });
            });
            ui.separator();
            ScrollArea::vertical().id_salt("help-body").auto_shrink([false, false]).show(ui, |ui| {
                if !s.query.trim().is_empty() {
                    ui.label(RichText::new(format!("{} commands match “{}”", hits.len(), s.query.trim())).strong());
                    for (a, c) in hits.iter().take(300) {
                        row(app, ui, a, c);
                    }
                } else if s.topic == 0 {
                    for l in OVERVIEW.lines() {
                        let t = l.trim_start_matches('#').trim().replace("**", "").replace('`', "");
                        if l.starts_with('#') {
                            ui.label(RichText::new(t).heading());
                        } else {
                            ui.label(t);
                        }
                    }
                } else if let Some(a) = areas.get(s.topic - 1) {
                    ui.label(RichText::new(*a).heading());
                    for (c, _) in commands_of(a) {
                        row(app, ui, a, c);
                    }
                }
            });
        });
    });
    s.open = open;
    put(ctx, s);
}

/// A command and the key it has in the key set in use.
fn row(app: &App, ui: &mut egui::Ui, area: &str, command: &str) {
    let spec = crate::keycmds::shortcut_for(app, command).unwrap_or_default();
    let keys = if spec.is_empty() { String::new() } else { crate::keymap::display_for(command, &spec) };
    ui.horizontal(|ui| {
        ui.label(command);
        ui.weak(format!("({area})"));
        if !keys.is_empty() {
            ui.label(RichText::new(keys).monospace());
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_guide_has_areas_and_finds_commands() {
        assert!(areas().contains(&"Global Commands"));
        assert!(commands_of("Global Commands").iter().any(|c| c.0 == "Record"));
        assert!(search("record repeat").iter().any(|c| c.1 == "Record Repeat"));
        assert!(search("").is_empty());
    }

    #[test]
    fn help_opens_the_window_in_the_app() {
        let ctx = Context::default();
        assert!(!is_open(&ctx));
        assert!(command(&ctx, "Bramble Studio Help"));
        assert!(is_open(&ctx));
        assert!(!command(&ctx, "Open Mixer"));
    }
}
