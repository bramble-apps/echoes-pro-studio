//! Controller Assignments (Expert view) helpers for the Key and Key Command classes:
//! - Class Key: the keystroke typed in the Key field, not case-sensitive ("a", "A"; "enter",
//!   "Enter"), sent as a press and a release;
//! - Class Key Command: the Command pop-up with a search field at its top; typing letters
//!   filters it to the matching key commands;
//! - Key Repeat: an assignment repeats at the desktop's keyboard repeat rate, after its
//!   "delay until repeat" (GNOME's or KDE's keyboard settings; Logic uses the Mac's).

#[allow(unused_imports)]
use crate::menuscroll::{PopupFit as _, ResponseFit as _, UiFit as _};
use std::time::Duration;

/// The desktop's keyboard repeat: the delay before repeating and the time between repeats.
pub fn repeat_timing() -> (Duration, Duration) {
    static T: std::sync::OnceLock<(Duration, Duration)> = std::sync::OnceLock::new();
    *T.get_or_init(|| {
        let gs = |key: &str| -> Option<u64> {
            let o = std::process::Command::new("gsettings").args(["get", "org.gnome.desktop.peripherals.keyboard", key]).output().ok()?;
            parse_gsettings_u32(&String::from_utf8_lossy(&o.stdout))
        };
        if let (Some(d), Some(i)) = (gs("delay"), gs("repeat-interval")) {
            return timing(d, i);
        }
        let kde = std::env::var_os("HOME").map(|h| std::path::PathBuf::from(h).join(".config/kcminputrc")).and_then(|p| std::fs::read_to_string(p).ok());
        if let Some(t) = kde.as_deref().and_then(parse_kde) {
            return t;
        }
        timing(500, 30)
    })
}

fn timing(delay_ms: u64, every_ms: u64) -> (Duration, Duration) {
    (Duration::from_millis(delay_ms.clamp(100, 3000)), Duration::from_millis(every_ms.clamp(5, 1000)))
}

/// "uint32 500" → 500.
pub fn parse_gsettings_u32(s: &str) -> Option<u64> {
    s.split_whitespace().last()?.parse().ok()
}

/// KDE's [Keyboard] RepeatDelay (ms) and RepeatRate (per second).
pub fn parse_kde(text: &str) -> Option<(Duration, Duration)> {
    let mut in_kb = false;
    let (mut d, mut r) = (None, None);
    for l in text.lines() {
        let l = l.trim();
        if l.starts_with('[') {
            in_kb = l == "[Keyboard]";
            continue;
        }
        if !in_kb {
            continue;
        }
        if let Some(v) = l.strip_prefix("RepeatDelay=") {
            d = v.trim().parse::<u64>().ok();
        } else if let Some(v) = l.strip_prefix("RepeatRate=") {
            r = v.trim().parse::<f64>().ok().filter(|x| *x > 0.0);
        }
    }
    Some(timing(d?, (1000.0 / r?).round() as u64))
}

/// The key a Key field names, whatever its case.
pub fn key_from_text(k: &str) -> Option<egui::Key> {
    let k = k.trim();
    if k.is_empty() {
        return None;
    }
    if let Some(key) = egui::Key::from_name(k) {
        return Some(key);
    }
    let lower = k.to_lowercase();
    let title: String = lower.chars().enumerate().map(|(i, c)| if i == 0 { c.to_ascii_uppercase() } else { c }).collect();
    egui::Key::from_name(&title).or_else(|| egui::Key::from_name(&k.to_uppercase())).or_else(|| egui::Key::ALL.iter().copied().find(|x| x.name().eq_ignore_ascii_case(k)))
}

/// A keystroke for the Key class: its press and its release.
pub fn keystroke(key: egui::Key) -> [egui::Event; 2] {
    let ev = |pressed| egui::Event::Key { key, physical_key: None, pressed, repeat: false, modifiers: egui::Modifiers::NONE };
    [ev(true), ev(false)]
}

/// The key commands whose names hold every typed word (any case), each once, in the Key
/// Commands window's order.
pub fn matching_commands(query: &str) -> Vec<String> {
    let words: Vec<String> = query.split_whitespace().map(|w| w.to_lowercase()).collect();
    let mut out: Vec<String> = Vec::new();
    for c in crate::keymap::all_commands() {
        let n = c.1.to_lowercase();
        if words.iter().all(|w| n.contains(w)) && !out.contains(&c.1) {
            out.push(c.1.clone());
        }
    }
    out
}

/// The Command pop-up: the chosen command; opened, a search field and the matching commands.
pub fn command_menu(ui: &mut egui::Ui, current: &mut String) -> bool {
    let mut changed = false;
    let id = ui.make_persistent_id("cs-cmd-search");
    let shown = if current.is_empty() { "(none)".to_string() } else { current.clone() };
    ui.menu_button_fit(shown, |ui| {
        ui.set_min_width(280.0);
        let mut q: String = ui.data(|d| d.get_temp(id)).unwrap_or_default();
        let te = ui.add(egui::TextEdit::singleline(&mut q).hint_text("Search").desired_width(260.0));
        if !te.has_focus() && q.is_empty() {
            te.request_focus();
        }
        ui.data_mut(|d| d.insert_temp(id, q.clone()));
        ui.separator();
        egui::ScrollArea::vertical().max_height(320.0).show(ui, |ui| {
            for name in matching_commands(&q).into_iter().take(200) {
                if ui.add(egui::Button::selectable(*current == name, &name)).clicked() {
                    *current = name;
                    changed = true;
                    ui.data_mut(|d| d.remove::<String>(id));
                    ui.close();
                }
            }
        });
    });
    changed
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_any_case() {
        assert_eq!(key_from_text("a"), Some(egui::Key::A));
        assert_eq!(key_from_text("A"), Some(egui::Key::A));
        assert_eq!(key_from_text("enter"), Some(egui::Key::Enter));
        assert_eq!(key_from_text("SPACE"), Some(egui::Key::Space));
        assert_eq!(key_from_text("pageup"), Some(egui::Key::PageUp));
        assert_eq!(key_from_text(""), None);
        let [p, r] = keystroke(egui::Key::A);
        assert!(matches!(p, egui::Event::Key { pressed: true, .. }) && matches!(r, egui::Event::Key { pressed: false, .. }));
    }

    #[test]
    fn desktop_repeat_settings() {
        assert_eq!(parse_gsettings_u32("uint32 660\n"), Some(660));
        assert_eq!(parse_kde("[Mouse]\nRepeatDelay=1\n[Keyboard]\nRepeatDelay=600\nRepeatRate=25\n"), Some((Duration::from_millis(600), Duration::from_millis(40))));
        assert_eq!(parse_kde("[Keyboard]\nNumLock=0\n"), None);
        let (d, e) = repeat_timing();
        assert!(d >= Duration::from_millis(100) && e >= Duration::from_millis(5));
    }

    #[test]
    fn search_filters_commands() {
        let all = matching_commands("");
        let some = matching_commands("cycle");
        assert!(!some.is_empty() && some.len() < all.len());
        assert!(some.iter().all(|c| c.to_lowercase().contains("cycle")));
        // (several words: each must be there, any order and case)
        let two = matching_commands("MODE cycle");
        assert!(two.iter().all(|c| { let l = c.to_lowercase(); l.contains("cycle") && l.contains("mode") }));
    }
}
