//! Bramble: the interface size (Settings ▸ View ▸ General, under Bramble, the suite's Scaling:
//! Default follows the system, or a percentage), and Increase / Decrease / Default Interface
//! Size as key commands (Shift+Ctrl =, Shift+Ctrl -, Shift+Ctrl 0, which Logic leaves free; Ctrl
//! with the "+" key itself on any keyboard layout, Shift+4 on a Turkish one, also makes it
//! larger). Logic's own Ctrl = and Ctrl - stay its Waveform Vertical Zoom: egui's built-in
//! keyboard zoom, which took them too, is off.

use crate::app::App;

pub const KEY: &str = "View / Bramble / Scaling";
pub const COMMANDS: &[&str] = &["Increase Interface Size", "Decrease Interface Size", "Default Interface Size"];

/// The sizes the Scaling field takes (a typed one is kept inside them), as the suite's choices.
pub const MIN: u32 = 50;
pub const MAX: u32 = 500;

/// What the Scaling field shows for a size ("Default", "166%").
pub fn label(pct: u32) -> String {
    if pct == 0 { "Default".into() } else { format!("{pct}%") }
}

/// A size typed into the Scaling field ("166", "166 %", "1.66x" is not one): Some(0) for
/// Default (or an empty field), the percentage kept between MIN and MAX; None for anything
/// that isn't a number.
pub fn parse(text: &str) -> Option<u32> {
    let t = text.trim().trim_end_matches('%').trim();
    if t.is_empty() || t.eq_ignore_ascii_case("default") {
        return Some(0);
    }
    let v: f32 = t.replace(',', ".").parse().ok()?;
    v.is_finite().then(|| (v.round() as i64).clamp(MIN as i64, MAX as i64) as u32)
}

/// The chosen size in percent (0: Default, the system's).
pub fn pct(app: &App) -> u32 {
    app.logic_settings.0.get(KEY).and_then(|v| v.parse().ok()).unwrap_or(0)
}

pub fn set(app: &mut App, pct: u32) {
    app.logic_settings.0.insert(KEY.into(), pct.to_string());
    app.logic_settings.save();
}

/// One step up or down the suite's choices from what the window shows now.
pub fn step(now_pct: u32, up: bool) -> u32 {
    let c = &kn_ui::scale::CHOICES;
    if up { c.iter().copied().find(|&p| p > now_pct).unwrap_or(c[c.len() - 1]) } else { c.iter().rev().copied().find(|&p| p < now_pct).unwrap_or(c[0]) }
}

/// The size the window has now, in percent of a point a pixel.
fn shown_pct(app: &App, ctx: &egui::Context) -> u32 {
    match pct(app) {
        0 => (ctx.pixels_per_point() * 100.0).round() as u32,
        p => p,
    }
}

pub fn command(app: &mut App, name: &str) -> bool {
    let ctx = app.ctx.clone();
    match name {
        "Increase Interface Size" | "Decrease Interface Size" => {
            let p = step(shown_pct(app, &ctx), name.starts_with("Increase"));
            set(app, p);
        }
        "Default Interface Size" => set(app, 0),
        _ => return false,
    }
    kn_ui::scale::apply(&ctx, pct(app));
    true
}

/// Ctrl and the "+" key (whatever Shift it takes on the layout; the keypad's too).
pub fn key_press(app: &mut App, key: egui::Key, m: egui::Modifiers) -> bool {
    if key == egui::Key::Plus && (m.command || m.ctrl) && !m.alt {
        return command(app, "Increase Interface Size");
    }
    false
}

/// Each frame: the window at the chosen size; egui's own keyboard zoom off.
pub fn frame(app: &App, ctx: &egui::Context) {
    if ctx.options(|o| o.zoom_with_keyboard) {
        ctx.options_mut(|o| o.zoom_with_keyboard = false);
    }
    kn_ui::scale::apply(ctx, pct(app));
}

#[cfg(test)]
mod tests {
    #[test]
    fn steps_follow_the_suites_choices() {
        assert_eq!(super::step(100, true), 110);
        assert_eq!(super::step(100, false), 90);
        assert_eq!(super::step(105, true), 110);
        assert_eq!(super::step(500, true), 500);
        assert_eq!(super::step(50, false), 50);
        // (a typed size steps to the suite's next choice)
        assert_eq!(super::step(166, true), 175);
        assert_eq!(super::step(166, false), 150);
    }

    /// Issue 12: any percentage can be typed into the Scaling field.
    #[test]
    fn typed_sizes() {
        use super::parse;
        assert_eq!(parse("166"), Some(166));
        assert_eq!(parse("166%"), Some(166));
        assert_eq!(parse(" 166 % "), Some(166));
        assert_eq!(parse("137.6"), Some(138));
        assert_eq!(parse("Default"), Some(0));
        assert_eq!(parse(""), Some(0));
        assert_eq!(parse("10"), Some(super::MIN), "kept to the smallest size");
        assert_eq!(parse("9000"), Some(super::MAX), "kept to the largest size");
        assert_eq!(parse("big"), None);
        assert_eq!(super::label(166), "166%");
        assert_eq!(super::label(0), "Default");
    }
}
