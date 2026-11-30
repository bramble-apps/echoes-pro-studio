//! The lead key (the user, 2026-11-17): Logic keys that have no free Linux press once ⌘ is Ctrl
//! and ⌥ is Alt (97 of the U.S. set's ⌃ keys) are pressed in two steps: the lead key (Ctrl+Space
//! by default, the Key Commands window's "Control Key (Lead)"), released, then the key with the
//! modifiers it has besides ⌃: Logic's ⌃⌥⌘X is Ctrl+Space, then Ctrl+Alt+X. Menus, help tags and
//! the Key Commands window show it so ("Ctrl+Space, Ctrl+Alt+X": keymap::display_for). While the
//! lead key waits, a small "Control…" hint shows; it times out after 2 s, Esc cancels it, and any
//! other key ends it (running that key's lead command, if it has one).

use std::sync::Mutex;

use egui::{Align2, Color32, Key, Modifiers};

use crate::app::App;
use crate::keymap::{self, Focus, Press};

pub const COMMANDS: &[&str] = &["Control Key (Lead)"];

/// How long the lead key waits for the next key (seconds).
pub const TIMEOUT: f64 = 2.0;

/// When the lead key was pressed (egui time), while it waits.
static PENDING: Mutex<Option<f64>> = Mutex::new(None);

fn pending() -> Option<f64> {
    PENDING.lock().ok().and_then(|p| *p)
}

fn set_pending(v: Option<f64>) {
    if let Ok(mut p) = PENDING.lock() {
        *p = v;
    }
}

/// What a key press does to the lead key state.
#[derive(Debug, PartialEq)]
pub enum Step {
    /// Not the lead key's business: the press runs as usual.
    Pass,
    /// The lead key: now waiting.
    Wait,
    /// Esc (or a press after the timeout handled as Pass): stopped waiting.
    Cancel,
    /// The press after the lead key: these commands, tried in order.
    Run(Vec<&'static str>),
}

/// The state machine, without the app (for tests): `waiting_since` is when the lead key was
/// pressed, `now` the press's time.
pub fn step(waiting_since: Option<f64>, now: f64, key: Key, m: Modifiers, focus: Focus) -> Step {
    if let Some(t) = waiting_since {
        if now - t <= TIMEOUT {
            if key == Key::Escape {
                return Step::Cancel;
            }
            return Step::Run(keymap::lead_commands_for(key, m, focus));
        }
    }
    match keymap::lead_key() {
        Some((k, p)) if k == key && Press::of(m) == p => Step::Wait,
        _ => Step::Pass,
    }
}

/// A key press in the main window (app.rs, before the key commands): true when the lead key
/// used it.
pub fn key_press(app: &mut App, ctx: &egui::Context, key: Key, m: Modifiers, focus: Focus) -> bool {
    let now = ctx.input(|i| i.time);
    match step(pending(), now, key, m, focus) {
        Step::Pass => {
            set_pending(None);
            false
        }
        Step::Wait => {
            set_pending(Some(now));
            ctx.request_repaint_after(std::time::Duration::from_secs_f64(TIMEOUT));
            true
        }
        Step::Cancel => {
            set_pending(None);
            true
        }
        Step::Run(cmds) => {
            set_pending(None);
            for c in cmds {
                if app.key_command(ctx, c) {
                    break;
                }
            }
            true
        }
    }
}

/// The "Control…" hint while the lead key waits (each frame).
pub fn hint(ctx: &egui::Context) {
    let Some(t) = pending() else { return };
    let now = ctx.input(|i| i.time);
    if now - t > TIMEOUT {
        set_pending(None);
        return;
    }
    ctx.request_repaint_after(std::time::Duration::from_secs_f64((TIMEOUT - (now - t)).max(0.05)));
    let screen = ctx.content_rect();
    let pos = egui::pos2(screen.center().x, screen.bottom() - 72.0);
    egui::Area::new(egui::Id::new("lead-key-hint")).order(egui::Order::Tooltip).pivot(Align2::CENTER_BOTTOM).fixed_pos(pos).interactable(false).show(ctx, |ui| {
        egui::Frame::new().fill(Color32::from_rgba_unmultiplied(30, 30, 30, 235)).stroke(egui::Stroke::new(1.0, Color32::from_gray(80))).corner_radius(6.0).inner_margin(egui::Margin::symmetric(12, 6)).show(ui, |ui| {
            ui.label(egui::RichText::new("Control…").font(crate::look::regular(13.0)).color(Color32::from_gray(235)));
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ctrl() -> Modifiers {
        Modifiers::COMMAND | Modifiers::CTRL
    }

    #[test]
    fn lead_key_then_the_key_runs_the_control_command() {
        // Ctrl+Space waits; then Ctrl+Alt+R (Logic ⌃⌥⌘R) is Free Tempo Recording
        assert_eq!(step(None, 0.0, Key::Space, ctrl(), Focus::Tracks), Step::Wait);
        let r = step(Some(0.0), 0.5, Key::R, ctrl() | Modifiers::ALT, Focus::Tracks);
        assert_eq!(r, Step::Run(vec!["Free Tempo Recording"]));
        // Esc cancels; after the timeout the key is an ordinary press again
        assert_eq!(step(Some(0.0), 0.5, Key::Escape, Modifiers::NONE, Focus::Tracks), Step::Cancel);
        assert_eq!(step(Some(0.0), 2.5, Key::R, ctrl() | Modifiers::ALT, Focus::Tracks), Step::Pass);
        // plain Space still plays
        assert_eq!(step(None, 0.0, Key::Space, Modifiers::NONE, Focus::Tracks), Step::Pass);
    }

    #[test]
    fn shown_as_two_steps() {
        assert_eq!(keymap::display_for("Free Tempo Recording", "⌃⌥⌘R"), "Ctrl+Space, Ctrl+Alt+R");
        assert_eq!(keymap::display_for("Toggle Cycle Preview", "⌃C"), "Ctrl+Space, C");
        assert_eq!(keymap::display_for("Convert Regions to New Regions", "⌥⌘R"), "Ctrl+Space, Ctrl+Alt+Shift+R");
        assert_eq!(keymap::display_for(keymap::LEAD, "⌘˽"), "Ctrl+Space");
    }

    /// Every key of the U.S. set Studio can press now has a press: direct or after the lead key;
    /// every lead binding runs its command from that press, and no two lead bindings of groups
    /// active together share one.
    #[test]
    fn every_key_has_a_press() {
        let b = keymap::defaults();
        let l = keymap::default_leads();
        let mut missing = Vec::new();
        for line in include_str!("../data/keys.txt").lines().filter(|l| !l.starts_with('#')) {
            let mut it = line.split('\t');
            let (Some(_), Some(c), Some(s)) = (it.next(), it.next(), it.next()) else { continue };
            if keymap::parse_logic(s).is_some() && !b.iter().chain(l).any(|x| x.command == c && x.spec == s) {
                missing.push(format!("{s} {c}"));
            }
        }
        assert!(missing.is_empty(), "{missing:?}");
        assert!(l.len() >= 90, "{}", l.len());
        for (i, x) in l.iter().enumerate() {
            for y in &l[i + 1..] {
                assert!(!(x.key == y.key && (x.cmd, x.alt, x.shift) == (y.cmd, y.alt, y.shift) && keymap::shares(&x.area, &y.area)), "{} {} / {} {}", x.spec, x.command, y.spec, y.command);
            }
            let m = Modifiers { alt: x.alt, shift: x.shift, ctrl: x.cmd, command: x.cmd, mac_cmd: false };
            for f in [Focus::Tracks, Focus::PianoRoll, Focus::Mixer, Focus::Score, Focus::EventList] {
                if keymap::areas(f).contains(&x.area.as_str()) {
                    assert!(keymap::lead_commands_for(x.key, m, f).contains(&x.command.as_str()), "{} {}", x.spec, x.command);
                }
            }
            let shown = keymap::display_for(&x.command, &x.spec);
            assert!(shown.starts_with("Ctrl+Space, "), "{} → {shown}", x.spec);
        }
    }
}
