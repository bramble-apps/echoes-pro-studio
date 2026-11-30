//! Settings ▸ View ▸ General's help-tag options: "Show beats and time in help tags" adds the
//! time under every position a help tag shows.

use crate::app::App;

pub const BEATS_AND_TIME: &str = "View / General / Show beats and time in help tags";
pub const DEFAULT_VALUES: &str = "View / General / Show default values";

/// "Show default values" (help tags on): read by the controls that have no App at hand.
static SHOW_DEFAULTS: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Each frame: the help-tag settings the controls read.
pub fn sync(app: &App, tags_on: bool) {
    SHOW_DEFAULTS.store(tags_on && app.logic_settings.on(DEFAULT_VALUES), std::sync::atomic::Ordering::Relaxed);
}

/// A control's help tag ("Cutoff: 1200 Hz"), with its default value after it when Show default
/// values is on.
pub fn param_tag(label: &str, value: &str, default: &str) -> String {
    param_tag_with(SHOW_DEFAULTS.load(std::sync::atomic::Ordering::Relaxed), label, value, default)
}

/// A command's help tag with the key command assigned to it in the key set in use ("Split at
/// Playhead (Ctrl+T)").
pub fn with_key(app: &App, command: &str) -> String {
    let spec = crate::keycmds::shortcut_for(app, command).unwrap_or_default();
    let keys = if spec.is_empty() { String::new() } else { crate::keymap::display_for(command, &spec) };
    if keys.is_empty() { command.to_string() } else { format!("{command} ({keys})") }
}

pub fn param_tag_with(defaults: bool, label: &str, value: &str, default: &str) -> String {
    if defaults && !default.is_empty() {
        format!("{label}: {value}\nDefault: {default}")
    } else {
        format!("{label}: {value}")
    }
}

/// The rows a help tag shows, with the time after each position when the setting is on.
pub fn decorate(app: &App, rows: Vec<(String, String)>) -> Vec<(String, String)> {
    if !app.logic_settings.on(BEATS_AND_TIME) {
        return rows;
    }
    let sig = app.project.as_ref().map_or((4, 4), |p| p.signature);
    let mut out = Vec::with_capacity(rows.len() + 1);
    for (k, v) in rows {
        let time = is_position(&k).then(|| crate::eventedit::parse_position(&v, sig)).flatten();
        out.push((k, v));
        if let Some(t) = time {
            out.push((String::new(), crate::prefs::time_text(&app.logic_settings, &app.proj, app.seconds_at(t as f64))));
        }
    }
    out
}

fn is_position(label: &str) -> bool {
    matches!(label.trim_end_matches(':'), "Position" | "Start" | "Move")
}

#[cfg(test)]
mod tests {
    #[test]
    fn default_values_in_param_tags() {
        assert_eq!(super::param_tag_with(false, "Cutoff", "1200 Hz", "800 Hz"), "Cutoff: 1200 Hz");
        assert_eq!(super::param_tag_with(true, "Cutoff", "1200 Hz", "800 Hz"), "Cutoff: 1200 Hz\nDefault: 800 Hz");
    }

    use super::*;

    #[test]
    fn time_follows_positions() {
        let mut app = crate::tm::test_app();
        let rows = vec![("Position:".to_string(), "2 1 1 1".to_string()), ("Length:".into(), "1 0 0 0".into())];
        assert_eq!(decorate(&app, rows.clone()).len(), 2);
        app.logic_settings.0.insert(BEATS_AND_TIME.into(), "1".into());
        let d = decorate(&app, rows);
        assert_eq!(d.len(), 3);
        assert_eq!(d[1].0, "");
        assert!(d[1].1.contains(':'), "{:?}", d[1]);
    }
}
