//! Score round 11: the Region inspector's Score pop-up (under its More disclosure: the MIDI
//! region's staff style, Auto = the track's), shared with the Score Editor's Region inspector.

use crate::app::App;

/// The Score pop-up's items ("Auto (<track style>)", then every staff style) and the region's.
pub fn region_score_choices(app: &App, t: usize, r: usize) -> (Vec<String>, usize) {
    let style = crate::score::style_of(app, t);
    let all = crate::scorestyle::all(app);
    let mut names = vec![format!("Auto ({})", style.name)];
    names.extend(all.iter().map(|s| s.shown_name()));
    let own = (|| {
        let tr = app.project.as_ref()?.tracks.get(t)?;
        let start = tr.regions.get(r)?.start;
        app.project.as_ref()?.score.track(tr.extra.id)?.region_styles.get(&start).cloned()
    })();
    let cur = own.and_then(|n| all.iter().position(|s| s.name == n)).map_or(0, |k| k + 1);
    (names, cur)
}

/// Sets the region's staff style from the pop-up (0: Auto), undoably.
pub fn set_region_score(app: &mut App, t: usize, r: usize, k: usize) {
    let all = crate::scorestyle::all(app);
    let name = if k == 0 { String::new() } else { all.get(k - 1).map(|s| s.name.clone()).unwrap_or_default() };
    crate::scorelevel::set_region_style(app, &[(t, r)], &name);
}

// ---- the Score Editor's Automation Mode pop-up -------------------------------------------------

thread_local! {
    static IN_SCORE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// The automation header in the Score Editor's inspector (automation::header, in the Score's
/// colours).
pub fn auto_header(app: &mut App, ui: &mut eframe::egui::Ui, r: eframe::egui::Rect, t: usize) {
    IN_SCORE.with(|c| c.set(true));
    crate::automation::header(app, ui, r, t);
    IN_SCORE.with(|c| c.set(false));
}

/// The Score Editor's Automation Mode colours (Logic's Score inspector): Off white text on gray;
/// Read bright green text on gray without automation data, bright green text on green with it;
/// the other modes as everywhere. None outside the Score Editor.
pub fn auto_look(app: &App, t: usize) -> Option<(String, eframe::egui::Color32, eframe::egui::Color32)> {
    if !IN_SCORE.with(|c| c.get()) {
        return None;
    }
    Some(score_look(app, t))
}

pub fn score_look(app: &App, t: usize) -> (String, eframe::egui::Color32, eframe::egui::Color32) {
    use crate::automation::AutoMode;
    use eframe::egui::Color32;
    let (label, bg, fg) = crate::automation::mode_look(app, t);
    let has_data = app.project.as_ref().and_then(|p| p.tracks.get(t)).is_some_and(|tr| tr.automation.iter().any(|l| !l.points.is_empty()));
    let gray = Color32::from_gray(0x4a);
    let bright = Color32::from_rgb(0x7c, 0xff, 0x6c);
    match crate::automation::mode(app, t) {
        AutoMode::Off => (label, gray, Color32::WHITE),
        AutoMode::Read if has_data => (label, Color32::from_rgb(0x2a, 0x7a, 0x34), bright),
        AutoMode::Read => (label, gray, bright),
        _ => (label, bg, fg),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::Color32;

    #[test]
    fn score_automation_mode_colours() {
        let mut a = crate::tm::test_app();
        let t = 0;
        if a.project.as_ref().map_or(true, |p| p.tracks.is_empty()) {
            return;
        }
        a.auto_mode.insert(t, crate::automation::AutoMode::Off);
        let (_, bg, fg) = score_look(&a, t);
        assert_eq!((bg, fg), (Color32::from_gray(0x4a), Color32::WHITE));
        // outside the Score Editor: the usual look
        assert!(auto_look(&a, t).is_none());
    }

    #[test]
    fn region_score_popup_sets_the_region_style() {
        let mut a = crate::tm::test_app();
        let Some(p) = a.project.as_ref() else { return };
        let Some(r) = p.tracks.first().and_then(|t| (!t.regions.is_empty()).then_some(0)) else { return };
        let (names, cur) = region_score_choices(&a, 0, r);
        assert!(names.len() > 2 && names[0].starts_with("Auto"));
        assert_eq!(cur, 0);
        set_region_score(&mut a, 0, r, 2);
        assert_eq!(region_score_choices(&a, 0, r).1, 2);
        set_region_score(&mut a, 0, r, 0);
        assert_eq!(region_score_choices(&a, 0, r).1, 0);
    }
}
