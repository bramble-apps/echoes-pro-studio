//! Settings, pointer shortcuts and track basics (studio-settings8): small behaviours Logic's
//! guide lists under "Settings, project settings, and key commands" and "Track basics" that
//! don't belong to one window.

#[allow(unused_imports)]
use crate::menuscroll::{PopupFit as _, ResponseFit as _, UiFit as _};
use lg_core::arrange::StackKind;
use lg_core::project::Track;

pub const COMMANDS: &[&str] = &["Increase Last Clicked Parameter by 1", "Decrease Last Clicked Parameter by 1", "Increase Last Clicked Parameter by 10", "Decrease Last Clicked Parameter by 10", "Toggle Alignment Guides"];

/// Option-click on a stack's disclosure triangle: every track stack opens (or closes).
pub fn set_all_stacks(tracks: &mut [Track], open: bool) {
    for t in tracks.iter_mut() {
        if let Some(s) = t.extra.stack.as_mut().filter(|s| s.kind != StackKind::PackedFolder) {
            s.open = open;
        }
    }
}

/// Option-click a region with the Marquee tool (or Command-Option-click it with the Pointer):
/// the marquee covers the whole region; with Shift it runs from the start of the first clicked
/// region to the end of the last. False when no region is at `tick` on track `t`.
pub fn region_marquee(app: &mut crate::app::App, t: usize, tick: u32, extend: bool) -> bool {
    let Some((a, b)) = app.project.as_ref().and_then(|p| p.tracks.get(t)).and_then(|tr| tr.regions.iter().find(|r| tick >= r.start && tick < r.start + r.length)).map(|r| (r.start, r.start + r.length)) else {
        return false;
    };
    let m = match app.ta.regions.marquee.clone() {
        Some(mut m) if extend => {
            m.from = m.from.min(a);
            m.to = m.to.max(b);
            if !m.tracks.contains(&t) {
                let (lo, hi) = (m.tracks.iter().min().copied().unwrap_or(t).min(t), m.tracks.iter().max().copied().unwrap_or(t).max(t));
                m.tracks = (lo..=hi).collect();
            }
            m
        }
        _ => crate::regionops::Marquee { from: a, to: b, tracks: vec![t] },
    };
    app.ta.regions.marquee = Some(m);
    true
}

/// Command-click the cycle area: Skip Cycle on or off (Cycle turned on with it): playback
/// jumps over the range instead of repeating it.
pub fn toggle_skip_cycle(app: &mut crate::app::App) {
    let Ok(mut e) = app.engine.lock() else { return };
    let on = !e.ext.skip_cycle;
    e.ext.skip_cycle = on;
    drop(e);
    if app.ui_snap.valid {
        app.ui_snap.skip_cycle = on;
    }
    if on && !app.cycle_on() {
        app.toggle_cycle();
    }
}

pub fn skip_cycle(app: &crate::app::App) -> bool {
    app.skip_cycle_on()
}

/// The cycle area in Skip Cycle mode: diagonal stripes over it.
pub fn skip_stripes(app: &crate::app::App, p: &egui::Painter, r: egui::Rect) {
    if !skip_cycle(app) || !app.cycle_on() {
        return;
    }
    let p = p.with_clip_rect(r.intersect(p.clip_rect()));
    let mut x = r.min.x - r.height();
    while x < r.max.x {
        p.line_segment([egui::pos2(x, r.max.y), egui::pos2(x + r.height(), r.min.y)], egui::Stroke::new(2.0, egui::Color32::from_black_alpha(90)));
        x += 7.0;
    }
}

pub const SPLIT_LOOPS: &str = "General / Editing / Create new regions after splitting loops";

pub fn split_loops_on(app: &crate::app::App) -> bool {
    app.logic_settings.get(SPLIT_LOOPS) != "0"
}

/// Before a split: with Create new regions after splitting loops on, a selected looped MIDI
/// region with a cut in its repetitions has them turned into regions (Loops to Regions), which
/// join the selection so the cut splits them; off, the repetitions stay uncut.
pub fn split_loops(p: &mut lg_core::Project, mut sel: Vec<(usize, usize)>, cuts: &[u32], on: bool, bar: u32) -> Vec<(usize, usize)> {
    if !on {
        return sel;
    }
    let song_end = p.tracks.iter().flat_map(|t| t.regions.iter().map(|r| r.start + r.length)).max().unwrap_or(0).max(64 * bar);
    for (t, r) in sel.clone() {
        let Some(regions) = p.tracks.get_mut(t).map(|tr| &mut tr.regions) else { continue };
        let Some(rg) = regions.get(r) else { continue };
        if !rg.props.looped || rg.audio.is_some() || rg.length == 0 {
            continue;
        }
        let (end, to) = (rg.start + rg.length, crate::regconvert::loop_end(regions, r, song_end));
        if !cuts.iter().any(|&c| c >= end && c < to) {
            continue;
        }
        for m in crate::regconvert::loops_to_regions(regions, &[r], song_end) {
            let g = &regions[m];
            if cuts.iter().any(|&c| c > g.start && c < g.start + g.length) {
                sel.push((t, m));
            }
        }
    }
    sel
}

pub const CATCH_CONTENT: &str = "General / Catch / Catch content by position if Catch and Link are enabled";

/// The Piano Roll while playing with Catch on: the view pages to keep the playhead in sight;
/// with Catch content by position (and the editor linked to Content) it shows the region under
/// the playhead on the shown region's track; without, it stays on the shown region.
pub fn roll_catch(app: &mut crate::app::App, grid_w: f32, bar_t: f32) {
    if !app.playing() || app.catch_off || bar_t <= 0.0 || !crate::catchmode::state().roll_view {
        return;
    }
    let pos = app.position();
    if app.logic_settings.on(CATCH_CONTENT) && crate::rolllink::links().roll == 2 {
        if let Some((t, r)) = app.selected_region {
            let hit = app.project.as_ref().and_then(|p| p.tracks.get(t)).and_then(|tr| tr.regions.iter().position(|g| g.audio.is_none() && pos >= g.start as f64 && pos < (g.start + g.length) as f64));
            if let Some(k) = hit.filter(|&k| k != r) {
                app.selected_region = Some((t, k));
                app.selected_regions = vec![(t, k)];
                app.selected_notes.clear();
            }
        }
    }
    let bars = (pos / bar_t as f64) as f32;
    let visible = grid_w / app.roll_bar_w.max(1.0);
    if bars < app.roll_scroll_x || bars > app.roll_scroll_x + visible * 0.95 {
        app.roll_scroll_x = bars.max(0.0);
    }
}

thread_local! {
    /// A Scissors drag: (track, region, last tick scrubbed).
    static SCISSORS: std::cell::Cell<Option<(usize, usize, f32)>> = const { std::cell::Cell::new(None) };
}

pub fn scissors_start(app: &mut crate::app::App, t: usize, r: usize, tick: Option<f32>) {
    crate::tracks::scissors_select(app, t, r);
    SCISSORS.with(|s| s.set(tick.map(|k| (t, r, k))));
}

/// While the Scissors are dragged over a region: the project is scrubbed under the pointer
/// (audio too with Settings ▸ Audio ▸ Editing ▸ Scrubbing with audio in Tracks area); the region
/// is cut where the button is released (on the division; Shift: anywhere).
pub fn scissors_drag(app: &mut crate::app::App, ui: &egui::Ui, left: f32, px_per_tick: f32, scroll_ticks: f32) {
    let Some((t, r, last)) = SCISSORS.with(|s| s.get()) else { return };
    let Some(pp) = ui.input(|i| i.pointer.latest_pos()) else { return };
    let tick = ((pp.x - left) / px_per_tick.max(1e-6) + scroll_ticks).max(0.0);
    let cut = crate::tracks::scissors_at(app, tick as u32, ui.input(|i| i.modifiers.shift));
    if ui.input(|i| i.pointer.primary_down()) {
        // (held: a help tag with where the split falls)
        let sig = app.project.as_ref().map_or((4, 4), |p| p.signature);
        app.help_tag = Some(vec![("Split".into(), String::new()), ("Position:".into(), crate::app::bbdt(cut, sig))]);
        if (tick - last).abs() > 0.5 {
            let dt = ui.input(|i| i.stable_dt);
            crate::scrub::moved(app, last as f64, tick as f64, dt);
            SCISSORS.with(|s| s.set(Some((t, r, tick))));
        }
        return;
    }
    SCISSORS.with(|s| s.set(None));
    crate::tracks::scissors_select(app, t, r);
    app.split_at(&[cut]);
}

pub const AUTO_BUS: &str = "Audio / General / Automatic Bus Assignment Uses:";

/// The first bus (0-based) Studio picks by itself for a new aux: Automatic Bus Assignment Uses
/// All Busses (bus 1), or Busses 9 / 17 / 33 / 65 and above.
pub fn first_auto_bus(app: &crate::app::App) -> usize {
    auto_bus_from(&app.logic_settings.get(AUTO_BUS))
}

pub fn auto_bus_from(choice: &str) -> usize {
    choice.split_whitespace().find_map(|w| w.parse::<usize>().ok()).map_or(0, |n| n.saturating_sub(1))
}

// ---- Settings ▸ General ▸ Notifications --------------------------------------------------------
// Dialogs with a "Do not show again" checkbox remember the button chosen; while remembered the
// dialog isn't shown and that button is taken. The Notifications pane lists them (Text,
// Triggered Button: a pop-up to change it when the dialog had several choices); Reset Selected
// Warnings / Delete and Reset All Warnings bring the dialogs back.

/// A suppressed warning: its text, the button it triggers, the dialog's choices.
#[derive(Clone, Debug, PartialEq)]
pub struct Warning {
    pub text: String,
    pub button: String,
    pub choices: Vec<String>,
}

thread_local! {
    static WARNINGS: std::cell::RefCell<Option<Vec<Warning>>> = const { std::cell::RefCell::new(None) };
    static SELECTED: std::cell::RefCell<std::collections::BTreeSet<usize>> = const { std::cell::RefCell::new(std::collections::BTreeSet::new()) };
    /// The "Do not show again" checkbox of the dialog being shown.
    static DONT_SHOW: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

fn warnings_path() -> Option<std::path::PathBuf> {
    if std::env::var_os("LG_SNAP").is_some() || cfg!(test) {
        return None;
    }
    let base = std::env::var_os("XDG_CONFIG_HOME").map(std::path::PathBuf::from).or_else(|| std::env::var_os("HOME").map(|h| std::path::PathBuf::from(h).join(".config")))?;
    Some(base.join("bramble-studio").join("notifications.txt"))
}

pub fn parse_warnings(text: &str) -> Vec<Warning> {
    text.lines().filter_map(|l| {
        let mut it = l.split('\t');
        let text = it.next()?.to_string();
        let button = it.next()?.to_string();
        let choices = it.next().map(|c| c.split('|').filter(|x| !x.is_empty()).map(String::from).collect()).unwrap_or_default();
        (!text.is_empty()).then_some(Warning { text, button, choices })
    }).collect()
}

pub fn warnings_text(w: &[Warning]) -> String {
    w.iter().map(|x| format!("{}\t{}\t{}\n", x.text, x.button, x.choices.join("|"))).collect()
}

fn with_warnings<R>(f: impl FnOnce(&mut Vec<Warning>) -> R) -> R {
    WARNINGS.with(|c| {
        let mut c = c.borrow_mut();
        let v = c.get_or_insert_with(|| warnings_path().and_then(|p| std::fs::read_to_string(p).ok()).map(|t| parse_warnings(&t)).unwrap_or_default());
        let before = v.clone();
        let r = f(v);
        if *v != before {
            if let Some(p) = warnings_path() {
                if let Some(d) = p.parent() {
                    let _ = std::fs::create_dir_all(d);
                }
                let _ = std::fs::write(p, warnings_text(v));
            }
        }
        r
    })
}

pub fn warnings() -> Vec<Warning> {
    with_warnings(|v| v.clone())
}

/// The button a suppressed dialog triggers (None: show the dialog).
pub fn suppressed(text: &str) -> Option<String> {
    with_warnings(|v| v.iter().find(|w| w.text == text).map(|w| w.button.clone()))
}

/// A dialog answered with its "Do not show again" box ticked: remembered with the button.
pub fn suppress(text: &str, button: &str, choices: &[&str]) {
    with_warnings(|v| {
        v.retain(|w| w.text != text);
        v.push(Warning { text: text.into(), button: button.into(), choices: choices.iter().map(|s| s.to_string()).collect() });
    });
}

/// Reset Selected Warnings (or Delete): those dialogs show again.
pub fn reset_selected() {
    let sel: Vec<usize> = SELECTED.with(|s| std::mem::take(&mut *s.borrow_mut()).into_iter().collect());
    with_warnings(|v| {
        for k in sel.into_iter().rev() {
            if k < v.len() {
                v.remove(k);
            }
        }
    });
}

/// Reset All Warnings: every suppressed dialog shows again.
pub fn reset_all() {
    SELECTED.with(|s| s.borrow_mut().clear());
    with_warnings(|v| v.clear());
}

pub fn any_selected() -> bool {
    SELECTED.with(|s| !s.borrow().is_empty())
}

/// The "Do not show again" checkbox for the dialog being drawn; its value.
pub fn dont_show_box(ui: &mut egui::Ui) -> bool {
    let mut on = DONT_SHOW.with(|c| c.get());
    ui.checkbox(&mut on, "Do not show again");
    DONT_SHOW.with(|c| c.set(on));
    on
}

/// A dialog closed with `button`: remembered when its box was ticked (and the box cleared).
pub fn answered(text: &str, button: &str, choices: &[&str]) {
    if DONT_SHOW.with(|c| c.replace(false)) {
        suppress(text, button, choices);
    }
}

/// The Notifications pane's table: Text and Triggered Button, a row per suppressed warning;
/// click to select (Shift / Command add), Delete resets the selected ones.
pub fn notifications_table(ui: &mut egui::Ui, p: &egui::Painter, head: egui::Rect, rows_from: f32, row_h: f32, nrows: usize, id: egui::Id) {
    use egui::{pos2, vec2, Align2, Color32, Rect, Sense};
    let list = warnings();
    let button_w = 120.0;
    let split = head.max.x - button_w;
    for (k, w) in list.iter().enumerate().take(nrows) {
        let r = Rect::from_min_size(pos2(head.min.x + 1.0, rows_from + k as f32 * row_h), vec2(head.width() - 2.0, row_h));
        let sel = SELECTED.with(|s| s.borrow().contains(&k));
        if sel {
            p.rect_filled(r, 0.0, Color32::from_rgb(0x2b, 0x5c, 0xc8));
        }
        p.with_clip_rect(Rect::from_min_max(r.min, pos2(split - 4.0, r.max.y))).text(pos2(r.min.x + 8.0, r.center().y), Align2::LEFT_CENTER, &w.text, crate::look::regular(13.0), Color32::from_gray(0xdf));
        let br = Rect::from_min_max(pos2(split, r.min.y), r.max);
        if w.choices.len() > 1 {
            let resp = ui.interact(br, id.with(("warn-btn", k)), Sense::click());
            p.text(pos2(br.min.x + 8.0, br.center().y), Align2::LEFT_CENTER, format!("{} ⌄", w.button), crate::look::regular(13.0), Color32::from_gray(0xdf));
            egui::Popup::menu(&resp).show_fit(|ui| {
                for c in &w.choices {
                    if ui.add(egui::Button::selectable(*c == w.button, c)).clicked() {
                        let (t, ch) = (w.text.clone(), w.choices.clone());
                        let chs: Vec<&str> = ch.iter().map(|s| s.as_str()).collect();
                        suppress(&t, c, &chs);
                        ui.close();
                    }
                }
            });
        } else {
            p.text(pos2(br.min.x + 8.0, br.center().y), Align2::LEFT_CENTER, &w.button, crate::look::regular(13.0), Color32::from_gray(0xdf));
        }
        let resp = ui.interact(Rect::from_min_max(r.min, pos2(split, r.max.y)), id.with(("warn", k)), Sense::click());
        if resp.clicked() {
            let add = ui.input(|i| i.modifiers.shift || i.modifiers.command);
            SELECTED.with(|s| {
                let mut s = s.borrow_mut();
                if !add {
                    s.clear();
                    s.insert(k);
                } else if !s.remove(&k) {
                    s.insert(k);
                }
            });
        }
    }
    if any_selected() && ui.input(|i| i.key_pressed(egui::Key::Delete) || i.key_pressed(egui::Key::Backspace)) {
        reset_selected();
    }
}

/// A dialog cancelled: its "Do not show again" box is cleared, nothing remembered.
pub fn clear_box() {
    DONT_SHOW.with(|c| c.set(false));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::App;

    fn app() -> App {
        let ctx = egui::Context::default();
        let mut a = App::new(&eframe::CreationContext::_new_kittest(ctx), None);
        a.set_project(crate::demo::song(), true);
        a
    }

    /// A MIDI track and one of its regions.
    fn midi_region(a: &App) -> (usize, usize) {
        let p = a.project.as_ref().unwrap();
        p.tracks.iter().enumerate().find_map(|(t, tr)| tr.regions.iter().position(|r| r.audio.is_none() && r.length > 0).map(|r| (t, r))).unwrap()
    }

    #[test]
    fn warnings_round_trip_and_reset() {
        let w = vec![Warning { text: "A question?".into(), button: "Keep".into(), choices: vec!["Keep".into(), "Split".into()] }, Warning { text: "Note".into(), button: "OK".into(), choices: vec![] }];
        assert_eq!(parse_warnings(&warnings_text(&w)), w);
        reset_all();
        assert!(suppressed(crate::regionparams::SPLIT_TEXT).is_none());
        suppress(crate::regionparams::SPLIT_TEXT, "Split", &["Keep", "Shorten", "Split"]);
        assert_eq!(suppressed(crate::regionparams::SPLIT_TEXT).as_deref(), Some("Split"));
        SELECTED.with(|s| s.borrow_mut().insert(0));
        assert!(any_selected());
        reset_selected();
        assert!(suppressed(crate::regionparams::SPLIT_TEXT).is_none() && !any_selected());
    }

    #[test]
    fn automatic_bus_assignment_starts_at_the_chosen_bus() {
        assert_eq!(auto_bus_from("All Busses"), 0);
        assert_eq!(auto_bus_from("Busses 9 and above"), 8);
        assert_eq!(auto_bus_from("Busses 65 and above"), 64);
        let mut a = app();
        a.logic_settings.0.insert(AUTO_BUS.into(), "Busses 17 and above".into());
        let k = crate::mixstate::new_aux(&mut a, None);
        assert!(a.auxes[k].bus >= 16);
    }

    #[test]
    fn option_click_marquees_a_whole_region() {
        let mut a = app();
        let (t, r) = midi_region(&a);
        let g = a.project.as_ref().unwrap().tracks[t].regions[r].clone();
        assert!(region_marquee(&mut a, t, g.start + 1, false));
        let m = a.ta.regions.marquee.clone().unwrap();
        assert_eq!((m.from, m.to, m.tracks), (g.start, g.start + g.length, vec![t]));
        assert!(!region_marquee(&mut a, t, u32::MAX - 10, false));
    }

    #[test]
    fn cutting_a_loop_makes_regions_of_the_repetitions() {
        let mut a = app();
        let (t, r) = midi_region(&a);
        let bar = a.bar_ticks();
        let p = a.project.as_mut().unwrap();
        // the region alone on its track, looped
        let mut g = p.tracks[t].regions[r].clone();
        g.props.looped = true;
        g.props.loop_to = g.start + g.length * 3;
        p.tracks[t].regions = vec![g.clone()];
        let cut = g.start + g.length + g.length / 2;
        let off = split_loops(p, vec![(t, 0)], &[cut], false, bar);
        assert_eq!((off.len(), p.tracks[t].regions.len()), (1, 1), "off: the loops aren't cut");
        let sel = split_loops(p, vec![(t, 0)], &[cut], true, bar);
        assert_eq!(p.tracks[t].regions.len(), 3, "on: the two repetitions became regions");
        assert!(!p.tracks[t].regions[0].props.looped);
        assert_eq!(sel.len(), 2, "the repetition with the cut joins the selection");
    }

    #[test]
    fn skip_cycle_jumps_over_the_range() {
        let mut a = app();
        a.set_cycle((3840, 7680));
        toggle_skip_cycle(&mut a);
        assert!(skip_cycle(&a) && a.cycle_on());
        toggle_skip_cycle(&mut a);
        assert!(!skip_cycle(&a));
    }
}

/// Shift-click in the ruler: the cycle area takes the length of the marker at `tick` (if any)
/// and Cycle goes on.
pub fn cycle_to_marker_at(app: &mut crate::app::App, tick: u32) -> bool {
    let end = crate::markers::end(app);
    let Some(k) = (0..app.markers.len()).find(|&k| app.markers[k].0 <= tick && tick < lg_core::markers::end_of(&app.markers, k, end)) else { return false };
    let r = (app.markers[k].0, lg_core::markers::end_of(&app.markers, k, end));
    app.set_cycle(r);
    if !app.cycle_on() {
        app.toggle_cycle();
    }
    true
}

// ---- Step Sequencer pointer shortcuts ------------------------------------------------------------
thread_local! {
    /// An Option-drag resetting values is under way (one undo step for it).
    static STEP_RESET: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// A Command-press in a value edit mode: (row, step, was on).
    static STEP_CMD: std::cell::Cell<Option<(usize, usize, bool)>> = const { std::cell::Cell::new(None) };
}

/// The first step of an Option-click or -drag reset (true: take the undo checkpoint).
pub fn step_reset_begin() -> bool {
    !STEP_RESET.with(|c| c.replace(true))
}

pub fn step_reset_end() {
    STEP_RESET.with(|c| c.set(false));
}

pub fn step_cmd_press(on: bool, row: usize, step: usize, was_on: bool) {
    STEP_CMD.with(|c| c.set(on.then_some((row, step, was_on))));
}

/// The button released after a Command-press: the step to turn off when it was a click on a
/// step that was already on (a drag ties instead).
pub fn step_cmd_release(pressed: &[(usize, usize)]) -> Option<(usize, usize)> {
    let (r, s, was_on) = STEP_CMD.with(|c| c.take())?;
    (was_on && pressed == [(r, s)]).then_some((r, s))
}

#[cfg(test)]
mod step_tests {
    #[test]
    fn command_click_turns_an_on_step_off_but_a_drag_ties() {
        super::step_cmd_press(true, 1, 3, true);
        assert_eq!(super::step_cmd_release(&[(1, 3)]), Some((1, 3)));
        super::step_cmd_press(true, 1, 3, true);
        assert_eq!(super::step_cmd_release(&[(1, 3), (1, 4)]), None, "a drag ties");
        super::step_cmd_press(true, 1, 3, false);
        assert_eq!(super::step_cmd_release(&[(1, 3)]), None, "an off step goes on");
        assert!(super::step_reset_begin());
        assert!(!super::step_reset_begin());
        super::step_reset_end();
        assert!(super::step_reset_begin());
    }
}

/// The Score's Page view: the Header Space as a purple line above the first staff of page 1;
/// dragging it up or down changes Project Settings ▸ Score ▸ Global (or Global Parts) ▸ Header
/// Space. The new value while dragged.
pub fn header_line(app: &mut crate::app::App, ui: &egui::Ui, p: &egui::Painter, page: egui::Rect, top: f32, header_cm: f32, cm: f32) -> Option<f32> {
    use egui::{pos2, Color32, Rect, Sense, Stroke};
    let y = page.min.y + top + header_cm * cm;
    let hot = Rect::from_min_max(pos2(page.min.x, y - 3.0), pos2(page.max.x, y + 3.0));
    let resp = ui.interact(hot, ui.id().with("score-header-line"), Sense::drag());
    let col = Color32::from_rgb(0x9b, 0x4d, 0xd6);
    p.hline(page.x_range(), y, Stroke::new(if resp.hovered() || resp.dragged() { 2.0 } else { 1.0 }, col));
    if resp.hovered() || resp.dragged() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeVertical);
    }
    if !resp.dragged() {
        return None;
    }
    let py = resp.interact_pointer_pos()?.y;
    let h = (((py - page.min.y - top) / cm.max(1e-3)) * 100.0).round() / 100.0;
    let h = h.clamp(0.0, 15.0);
    let sub = if crate::scoreset::parts_layout() { "Global Parts" } else { "Global" };
    app.proj.0.insert(format!("Score / {sub} / Header Space:"), format!("{h:.2}"));
    app.help_tag = Some(vec![("Header Space:".into(), format!("{h:.2} cm"))]);
    Some(h)
}

#[cfg(test)]
mod score_tests {
    #[test]
    fn bar_numbers_at_double_bars_and_pedal_position() {
        let mut v = crate::projsettings::Values::default();
        v.0.insert("Score / Numbers & Names / Step:".into(), "4".into());
        let f = crate::scoreset::fmt(&v);
        assert!(!f.bar_at_double && !f.count_multi);
        assert_eq!(f.bar_number_at(6, false, true), None, "off: Step decides");
        v.0.insert("Score / Numbers & Names / Show at double bars".into(), "1".into());
        v.0.insert("Score / Numbers & Names / Count multiple rests".into(), "1".into());
        let f = crate::scoreset::fmt(&v);
        assert_eq!(f.bar_number_at(6, false, true), Some(7));
        assert!(f.count_multi);
        assert_eq!(crate::scorelayout::opts(&crate::projsettings::Values::default()).pedal_pos, 9.0);
    }
}

#[cfg(test)]
mod key_tests {
    use super::*;

    #[test]
    fn last_clicked_parameter_and_alignment() {
        let ctx = egui::Context::default();
        let mut a = crate::app::App::new(&eframe::CreationContext::_new_kittest(ctx), None);
        let id = egui::Id::new("p");
        assert!(!command(&mut a, "Increase Last Clicked Parameter by 1"), "nothing clicked yet");
        clicked_param(id);
        assert!(command(&mut a, "Decrease Last Clicked Parameter by 10"));
        assert_eq!(param_steps(egui::Id::new("other")), None);
        assert_eq!(param_steps(id), Some(-10.0));
        assert_eq!(param_steps(id), None, "taken once");
        // Alignment Guides: an end or start snaps to the nearest edge within the tolerance
        assert_eq!(align_to(&[1000, 5000], 990, 400, 20), Some((1000, 1000)));
        assert_eq!(align_to(&[1000, 5000], 4590, 400, 20), Some((4600, 5000)));
        assert_eq!(align_to(&[1000], 2000, 400, 20), None);
        let was = alignment_guides();
        assert!(command(&mut a, "Toggle Alignment Guides"));
        assert_ne!(alignment_guides(), was);
    }
}

// ---- Increase / Decrease Last Clicked Parameter ----------------------------------------------------
thread_local! {
    /// The value control clicked last (knob or value slot) and steps waiting for it.
    static LAST_PARAM: std::cell::Cell<Option<egui::Id>> = const { std::cell::Cell::new(None) };
    static PARAM_STEPS: std::cell::Cell<Option<(egui::Id, f32)>> = const { std::cell::Cell::new(None) };
}

pub fn clicked_param(id: egui::Id) {
    LAST_PARAM.with(|c| c.set(Some(id)));
}

/// Steps waiting for control `id` (taken).
pub fn param_steps(id: egui::Id) -> Option<f32> {
    PARAM_STEPS.with(|c| match c.get() {
        Some((i, n)) if i == id => {
            c.set(None);
            Some(n)
        }
        _ => None,
    })
}

/// The key commands this file runs.
pub fn command(app: &mut crate::app::App, name: &str) -> bool {
    let n = match name {
        "Increase Last Clicked Parameter by 1" => 1.0,
        "Decrease Last Clicked Parameter by 1" => -1.0,
        "Increase Last Clicked Parameter by 10" => 10.0,
        "Decrease Last Clicked Parameter by 10" => -10.0,
        "Toggle Alignment Guides" => {
            let on = !ALIGN.load(std::sync::atomic::Ordering::Relaxed);
            ALIGN.store(on, std::sync::atomic::Ordering::Relaxed);
            app.tell(if on { "Alignment Guides on" } else { "Alignment Guides off" });
            return true;
        }
        _ => return false,
    };
    let Some(id) = LAST_PARAM.with(|c| c.get()) else { return false };
    PARAM_STEPS.with(|c| c.set(Some((id, n))));
    app.ctx.request_repaint();
    true
}

// ---- Alignment Guides (⌥⌘G) -------------------------------------------------------------------------
static ALIGN: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub fn alignment_guides() -> bool {
    ALIGN.load(std::sync::atomic::Ordering::Relaxed)
}

/// The edges a dragged region's start or end may align to: other regions' starts and ends.
pub fn align_to(edges: &[u32], start: u32, len: u32, tol: u32) -> Option<(u32, u32)> {
    let mut best: Option<(u32, u32, u32)> = None;
    for &e in edges {
        for (edge, new_start) in [(start, e), (start + len, e.saturating_sub(len))] {
            let d = edge.abs_diff(e);
            if d <= tol && best.is_none_or(|b| d < b.2) && (edge == start || e >= len) {
                best = Some((new_start, e, d));
            }
        }
    }
    best.map(|b| (b.0, b.1))
}

/// A region drag with Alignment Guides on: its start or end snaps to another region's edge
/// within 6 points, and a vertical guide line shows the edge. The (maybe moved) start.
pub fn align_guides(app: &crate::app::App, p: &egui::Painter, t: usize, r: usize, start: u32, px_per_tick: f32, x_of: &dyn Fn(u32) -> f32, lanes: egui::Rect) -> u32 {
    if !alignment_guides() {
        return start;
    }
    let Some(pr) = app.project.as_ref() else { return start };
    let Some(len) = pr.tracks.get(t).and_then(|x| x.regions.get(r)).map(|g| g.length) else { return start };
    let edges: Vec<u32> = pr.tracks.iter().enumerate().flat_map(|(k, tr)| tr.regions.iter().enumerate().filter(move |(j, _)| (k, *j) != (t, r)).flat_map(|(_, g)| [g.start, g.start + g.length])).collect();
    let tol = (6.0 / px_per_tick.max(1e-6)) as u32;
    let Some((ns, e)) = align_to(&edges, start, len, tol) else { return start };
    let x = x_of(e);
    p.vline(x, lanes.y_range(), egui::Stroke::new(1.0, egui::Color32::from_rgb(0xf5, 0xd0, 0x3c)));
    ns
}

// ---- dropping files on the Tracks area ------------------------------------------------------------

/// Audio files dropped on the window from the file manager: placed like a Browser drag (on the
/// track under the pointer at its position; below the tracks: new tracks, several: the Add
/// Selected Files to Tracks dialog). True when taken.
pub fn os_drop(app: &mut crate::app::App, dropped: &[std::path::PathBuf]) -> bool {
    if dropped.is_empty() || !dropped.iter().all(|p| crate::soundlib::is_audio(p)) {
        return false;
    }
    app.br.drag = Some(dropped.iter().map(|p| crate::browser::DragItem::File(p.clone(), None)).collect());
    true
}

/// A Command-drop on the line between two track headers (or two lanes): the items go on new
/// tracks inserted there. True when it was such a drop.
pub fn drop_between(app: &mut crate::app::App, items: &[crate::browser::DragItem], at: egui::Pos2) -> bool {
    let lanes = app.br.lanes;
    if !lanes.y_range().contains(at.y) || at.x > lanes.max.x || at.x < lanes.min.x - 400.0 {
        return false;
    }
    let rows = crate::trackarea::rows(app);
    let y = at.y - lanes.min.y + app.scroll_y;
    let Some(before) = rows.iter().position(|r| (r.y - y).abs() <= 6.0).filter(|&k| k > 0) else { return false };
    let tick = if lanes.contains(at) { ((at.x - lanes.min.x) / app.bar_w + app.scroll_x).max(0.0) * app.bar_ticks() as f32 } else { 0.0 };
    let mut row = before;
    for it in items {
        let n = app.project.as_ref().map_or(0, |p| p.tracks.len());
        crate::browser::drop_items(app, vec![it.clone()], None, tick as u32);
        let m = app.project.as_ref().map_or(0, |p| p.tracks.len());
        if m > n {
            crate::trackarea::move_track(app, m - 1, row);
            row += 1;
        }
    }
    true
}

// ---- the nudge value per display mode ---------------------------------------------------------------
// Project Settings ▸ General: with Use musical grid on (bars and beats) the nudge value is the
// app's (default a Division); off (time), a separate one (default 1 SMPTE frame).

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum TimeNudge {
    Ticks(u32),
    Secs(f64),
}

thread_local! {
    static TIME_NUDGE: std::cell::Cell<Option<TimeNudge>> = const { std::cell::Cell::new(None) };
}

fn frame_secs(app: &crate::app::App) -> f64 {
    let fps: f64 = app.proj.get("Synchronization / General / Frame Rate:").split_whitespace().next().and_then(|s| s.parse().ok()).unwrap_or(25.0);
    1.0 / fps.max(1.0)
}

/// The time mode's nudge value (default: one frame).
pub fn time_nudge(app: &crate::app::App) -> TimeNudge {
    TIME_NUDGE.with(|c| c.get()).unwrap_or(TimeNudge::Secs(frame_secs(app)))
}

/// The nudge value in ticks for the display mode in use.
pub fn nudge_ticks(app: &crate::app::App) -> u32 {
    if app.rec.musical_grid {
        return app.nudge;
    }
    match time_nudge(app) {
        TimeNudge::Ticks(t) => t,
        TimeNudge::Secs(s) => ((s * app.tempo() / 60.0 * lg_core::events::PPQ as f64).round() as u32).max(1),
    }
}

/// Set Nudge Value to … while time is shown (Use musical grid off): the time mode's value is set.
/// False in bars-and-beats mode (the app's value is set as before).
pub fn set_time_nudge(app: &mut crate::app::App, name: &str) -> bool {
    if app.rec.musical_grid {
        return false;
    }
    let bar = app.bar_ticks();
    let beat = bar / app.project.as_ref().map_or(4, |p| p.signature.0.max(1)) as u32;
    let v = match name.trim_start_matches("Set Nudge Value to ") {
        "Bar" => TimeNudge::Ticks(bar),
        "Beat" => TimeNudge::Ticks(beat),
        "Division" => TimeNudge::Ticks((beat / 4).max(1)),
        "Tick" => TimeNudge::Ticks(1),
        "10 ms" => TimeNudge::Secs(0.010),
        "1 ms" => TimeNudge::Secs(0.001),
        "SMPTE Frame" => TimeNudge::Secs(frame_secs(app)),
        "0.5 SMPTE Frame" => TimeNudge::Secs(frame_secs(app) / 2.0),
        "Sample" => TimeNudge::Secs(1.0 / crate::audio::rate() as f64),
        _ => return false,
    };
    TIME_NUDGE.with(|c| c.set(Some(v)));
    true
}

thread_local! {
    static LAST_TRACK: std::cell::Cell<Option<usize>> = const { std::cell::Cell::new(None) };
}

/// The editor tab (Piano Roll 0, Step Sequencer 2, Session Player 3) for a Default Region Type.
pub fn tab_for_region_type(t: lg_core::trackmix::RegionType) -> usize {
    match t {
        lg_core::trackmix::RegionType::Pattern => 2,
        lg_core::trackmix::RegionType::SessionPlayer => 3,
        _ => 0,
    }
}

/// When another instrument track gets selected with no region selected, the editor pane turns
/// to the editor of its Default Region Type (MIDI: Piano Roll, Pattern: Step Sequencer, Session
/// Player: Session Player).
pub fn editor_for_default_type(app: &crate::app::App, ctx: &egui::Context) {
    let t = app.selected_track;
    if LAST_TRACK.with(|c| c.replace(t)) == t || !crate::edpane::no_region_selected(app) {
        return;
    }
    if let Some(rt) = t.and_then(|t| app.project.as_ref()?.tracks.get(t)).map(|tr| tr.extra.set.default_region) {
        crate::edpane::set_nosel_tab(ctx, tab_for_region_type(rt));
    }
}

/// Settings ▸ Audio ▸ Devices ▸ Resulting Latency: its help tag, the distance sound travels in
/// the roundtrip latency (343 m/s).
pub fn latency_tag(v: &crate::settings::Values, key: &str) -> Option<String> {
    if key != "Audio / Devices / Resulting Latency:" {
        return None;
    }
    let n: f64 = v.get(crate::prefs::BUFFER).parse().unwrap_or(256.0);
    let ms = n / crate::audio::rate() as f64 * 1000.0 * 2.0 + 64.0 / crate::audio::rate() as f64 * 2000.0;
    let m = ms / 1000.0 * 343.0;
    Some(format!("Latency equals a distance of {m:.2} m ({:.1} ft) from the speakers", m * 3.281))
}

/// A region dragged below the last track: a new track of its type (audio or instrument, with
/// the source track's name) to move it to.
pub fn track_for_region(app: &mut crate::app::App, t: usize, r: usize) -> Option<usize> {
    let (kind, name) = app.project.as_ref().and_then(|p| p.tracks.get(t)).filter(|tr| tr.regions.get(r).is_some()).map(|tr| (tr.kind, tr.name.clone()))?;
    let kind = if kind == lg_core::TrackKind::Audio { kind } else { lg_core::TrackKind::Instrument };
    let nt = crate::browser::new_track(app, &name, kind)?;
    crate::trackarea::sync(app);
    Some(nt)
}

// ---- the audio engine's load: Performance Meter, overloads ----------------------------------------

/// The Custom LCD's Load Meters column width.
pub const LOAD_W: f32 = 70.0;

/// How far behind real time the engine may fall before it's an overload (microseconds): the
/// audio queued in the device's buffers covers a short lag, so single slow blocks are not a
/// dropout; falling this far behind is (playback would stutter).
pub const OVERLOAD_LAG_US: u32 = 40_000;

/// After each block the audio thread rendered: `secs` it took (waiting for the engine
/// included) against `budget` (the block's length in real time). The smoothed load is the
/// Performance Meter's; the time owed (`over`, µs: late blocks add, early ones pay back) past
/// OVERLOAD_LAG_US while playing is an overload. (Each 64-frame block measured on its own,
/// three late in a row, called any momentary spike an overload though the device's buffer
/// took it up: rendering is pulled several blocks per device callback.)
pub fn rendered(x: &mut crate::mixengine::EngineExt, secs: f64, budget: f64, playing: bool) {
    let ratio = secs / budget.max(1e-6);
    let r = ratio.clamp(0.0, 4.0) as f32;
    x.load = if r > x.load { r } else { x.load * 0.95 + r * 0.05 };
    if !playing {
        x.over = 0;
        return;
    }
    let owed = x.over as f64 + (secs - budget) * 1e6;
    x.over = owed.clamp(0.0, u32::MAX as f64) as u32;
    if x.over >= OVERLOAD_LAG_US {
        x.overload = true;
        x.over = 0;
    }
}

pub const OVERLOAD_KEY: &str = "Audio / General / Display audio engine overload message";

/// Each frame: an overload stops playback; with Display audio engine overload message on an
/// alert says so (off: playback just stops).
pub fn overload_frame(app: &mut crate::app::App) {
    if app.ui_snap.valid && !app.ui_snap.overload {
        return;
    }
    let hit = app.engine.lock().map(|mut e| std::mem::take(&mut e.ext.overload)).unwrap_or(false);
    if app.ui_snap.valid {
        app.ui_snap.overload = false;
    }
    if !hit {
        return;
    }
    if app.playing() {
        app.play_stop();
    }
    if app.logic_settings.on(OVERLOAD_KEY) {
        app.tell("System Overload. The audio engine was not able to process all required data in time.");
    }
}

pub fn load(app: &crate::app::App) -> f32 {
    app.engine_load()
}

thread_local! {
    /// The standalone Performance Meter window and its size (0, 1 bigger, 2 biggest).
    static METER: std::cell::Cell<Option<u8>> = const { std::cell::Cell::new(None) };
}

fn meter_bar(p: &egui::Painter, r: egui::Rect, v: f32) {
    use egui::Color32;
    p.rect_filled(r, 2.0, Color32::from_gray(0x20));
    let f = v.clamp(0.0, 1.0);
    let col = if v > 0.9 { Color32::from_rgb(0xe8, 0x4a, 0x3c) } else if v > 0.7 { Color32::from_rgb(0xf0, 0xc0, 0x30) } else { Color32::from_rgb(0x4c, 0xc2, 0x5a) };
    p.rect_filled(egui::Rect::from_min_size(r.min, egui::vec2(r.width() * f, r.height())), 2.0, col);
}

/// The Custom LCD's Load Meters: the CPU (audio engine) meter and HD (disk) meter; a
/// double-click opens the standalone Performance Meter (Command: bigger, Control-Option-
/// Command: biggest), again closes it.
pub fn lcd_load(app: &mut crate::app::App, ui: &egui::Ui, p: &egui::Painter, r: egui::Rect) {
    use egui::{pos2, vec2, Align2, Rect, Sense};
    let l = load(app);
    for (k, (name, v)) in [("CPU", l), ("HD", 0.0)].into_iter().enumerate() {
        let y = r.min.y + 12.0 + k as f32 * 16.0;
        p.text(pos2(r.min.x + 4.0, y), Align2::LEFT_CENTER, name, crate::look::regular(9.0), crate::look::lcd_dim());
        meter_bar(p, Rect::from_min_size(pos2(r.min.x + 26.0, y - 4.0), vec2(r.width() - 32.0, 8.0)), v);
    }
    let resp = ui.interact(r, ui.id().with("lcd-load"), Sense::click()).on_hover_text("Performance Meter (double-click: the Performance Meter window)");
    if resp.double_clicked() {
        let m = ui.input(|i| i.modifiers);
        // (Control-Option-Command: Ctrl+Alt on Linux, keymap's substitution rule)
        let size = if crate::keymap::held(m, crate::keymap::pointer_press("Control-Option-Command", &["Command"])) { 2 } else if m.command { 1 } else { 0 };
        METER.with(|c| c.set(if c.get().is_some() { None } else { Some(size) }));
    }
    ui.ctx().request_repaint_after(std::time::Duration::from_millis(100));
}

pub fn meter_open() -> Option<u8> {
    METER.with(|c| c.get())
}

pub fn toggle_meter(size: u8) {
    METER.with(|c| c.set(if c.get().is_some() { None } else { Some(size) }));
}

/// The standalone Performance Meter window: one meter per audio processing thread (Studio's
/// engine renders on one) and the disk meter, at the size it was opened with.
pub fn meter_window(app: &mut crate::app::App, ctx: &egui::Context) {
    let Some(size) = meter_open() else { return };
    let scale = [1.0, 1.6, 2.4][size.min(2) as usize];
    let mut open = true;
    let l = load(app);
    egui::Window::new("Performance Meter").open(&mut open).resizable(false).collapsible(false).show(ctx, |ui| {
        let w = 180.0 * scale;
        let (r, _) = ui.allocate_exact_size(egui::vec2(w, 44.0 * scale), egui::Sense::hover());
        let p = ui.painter();
        for (k, (name, v)) in [("Audio Thread 1", l), ("Disk I/O", 0.0)].into_iter().enumerate() {
            let y = r.min.y + (10.0 + k as f32 * 22.0) * scale;
            p.text(egui::pos2(r.min.x, y), egui::Align2::LEFT_CENTER, name, crate::look::regular(10.0 * scale), crate::look::text_dim());
            meter_bar(p, egui::Rect::from_min_size(egui::pos2(r.min.x + 80.0 * scale, y - 5.0 * scale), egui::vec2(w - 80.0 * scale, 10.0 * scale)), v);
        }
    });
    if !open {
        METER.with(|c| c.set(None));
    }
    ctx.request_repaint_after(std::time::Duration::from_millis(100));
}

#[cfg(test)]
mod load_tests {
    #[test]
    fn falling_behind_while_playing_is_an_overload() {
        let b = 64.0 / 48000.0;
        let mut x = crate::mixengine::EngineExt::default();
        super::rendered(&mut x, 0.3 * b, b, true);
        assert!((x.load - 0.3).abs() < 1e-6);
        super::rendered(&mut x, 0.1 * b, b, true);
        assert!(x.load > 0.1 && x.load < 0.3, "falls back slowly");
        for _ in 0..100 {
            super::rendered(&mut x, 1.5 * b, b, false);
        }
        assert!(!x.overload, "stopped: no overload");
        // a moment's spike (another program, a slow block) is taken up by the device's buffer
        for _ in 0..10 {
            super::rendered(&mut x, 1.5 * b, b, true);
        }
        for _ in 0..10 {
            super::rendered(&mut x, 0.5 * b, b, true);
        }
        assert!(!x.overload, "a short spike plays on");
        // slower than real time for a while: behind by more than the device holds
        for _ in 0..200 {
            super::rendered(&mut x, 1.5 * b, b, true);
        }
        assert!(x.overload);
    }
}

pub const MARQUEE_ZONES: &str = "General / Editing / Marquee tool click zones";
pub const SWIPE_ZONES: &str = "General / Editing / Quick Swipe and Take Editing click zones";

/// Where the Pointer is over a region with Marquee tool click zones on: the lower half (its
/// lower corners excepted: they resize and loop); with Quick Swipe and Take Editing click zones
/// on as well, a take folder's middle third (its upper third stays the Pointer's). A marquee
/// being dragged keeps it.
pub fn marquee_zone(app: &crate::app::App, ui: &egui::Ui, lanes: egui::Rect, top: f32, rows: &[crate::trackarea::Row], x_of: &dyn Fn(f32) -> f32) -> bool {
    if crate::regionops::marquee_active(app) {
        return true;
    }
    if !app.logic_settings.on(MARQUEE_ZONES) || app.drag.is_some() || ui.input(|i| i.pointer.any_down() && !i.pointer.any_pressed()) {
        return false;
    }
    let Some(pp) = ui.input(|i| i.pointer.hover_pos()).filter(|p| lanes.contains(*p)) else { return false };
    let Some(row) = rows.iter().find(|r| pp.y >= top + r.y - app.scroll_y && pp.y < top + r.y + r.h - app.scroll_y) else { return false };
    let Some(tr) = app.project.as_ref().and_then(|p| p.tracks.get(row.t)) else { return false };
    let y0 = top + row.y - app.scroll_y;
    tr.regions.iter().enumerate().any(|(gi, g)| {
        let (a, b) = (x_of(g.start as f32), x_of((g.start + g.length) as f32));
        if pp.x < a + 10.0 || pp.x > b - 10.0 {
            return false;
        }
        let f = (pp.y - y0) / row.h.max(1.0);
        let takes = crate::takes::owned(app, row.t, gi);
        if takes && app.logic_settings.on(SWIPE_ZONES) { f >= 1.0 / 3.0 && f < 2.0 / 3.0 } else { f >= 0.5 }
    })
}

// ---- audio devices kept with the project ------------------------------------------------------------
const DEV_KEYS: [(&str, &str); 2] = [("State / Devices / Output", crate::prefs::OUTPUT_DEVICE), ("State / Devices / Input", crate::prefs::INPUT_DEVICE)];

thread_local! {
    /// A project's output device that isn't connected: its name (the dialog asks).
    static MISSING: std::cell::RefCell<Option<String>> = const { std::cell::RefCell::new(None) };
}

/// The project saved: the audio devices chosen go with it.
pub fn store_devices(app: &mut crate::app::App) {
    for (pk, sk) in DEV_KEYS {
        app.proj.0.insert(pk.into(), app.logic_settings.get(sk));
    }
}

/// A project opened: its devices are used again; an output device that isn't there brings a
/// dialog (keep the current device, or pick another in Settings ▸ Audio).
pub fn restore_devices(app: &mut crate::app::App) {
    if app.automated {
        return;
    }
    let Some(want) = app.proj.0.get(DEV_KEYS[0].0).cloned().filter(|w| !w.is_empty()) else { return };
    if want == app.logic_settings.get(crate::prefs::OUTPUT_DEVICE) {
        return;
    }
    if want != "System Default" && !crate::prefs::devices(true).contains(&want) {
        MISSING.with(|m| *m.borrow_mut() = Some(want));
        return;
    }
    for (pk, sk) in DEV_KEYS {
        if let Some(v) = app.proj.0.get(pk).cloned() {
            app.logic_settings.0.insert(sk.into(), v);
        }
    }
    crate::prefs::open_output(app);
}

pub fn device_dialog(app: &mut crate::app::App, ctx: &egui::Context) {
    let Some(name) = MISSING.with(|m| m.borrow().clone()) else { return };
    let mut done = false;
    egui::Window::new("Audio Device").title_bar(false).collapsible(false).resizable(false).anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, -80.0)).show(ctx, |ui| {
        ui.label(format!("The audio device “{name}” used by this project isn't available."));
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            if ui.button("Settings…").clicked() {
                app.show_settings = true;
                app.settings_tab = "Audio".into();
                done = true;
            }
            if ui.button(format!("Use “{}”", app.logic_settings.get(crate::prefs::OUTPUT_DEVICE))).clicked() {
                done = true;
            }
        });
    });
    if done {
        MISSING.with(|m| *m.borrow_mut() = None);
    }
}

// ---- Software monitoring --------------------------------------------------------------------------
/// Settings ▸ Audio ▸ General ▸ Software monitoring (its row key keeps Logic's "(disabled)").
pub const SW_MONITOR: &str = "Audio / General / Software monitoring (disabled)";

static SW_BUTTON: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Incoming audio is heard through the channel strip and its plug-ins (default on).
pub fn software_monitoring(app: &crate::app::App) -> bool {
    app.logic_settings.get(SW_MONITOR) != "0"
}

pub fn toggle_software_monitoring(app: &mut crate::app::App) {
    let v = if software_monitoring(app) { "0" } else { "1" };
    app.logic_settings.0.insert(SW_MONITOR.into(), v.into());
    if !app.automated {
        app.logic_settings.save();
    }
}

pub fn sw_monitor_shown() -> bool {
    SW_BUTTON.load(std::sync::atomic::Ordering::Relaxed)
}

/// Customize Control Bar and Display ▸ Modes and Functions ▸ Software Monitoring.
pub(crate) fn set_sw_monitor_shown(on: bool) {
    SW_BUTTON.store(on, std::sync::atomic::Ordering::Relaxed);
}

pub fn sw_monitor_customize(ui: &mut egui::Ui) {
    let mut on = sw_monitor_shown();
    if ui.checkbox(&mut on, "Software Monitoring").changed() {
        SW_BUTTON.store(on, std::sync::atomic::Ordering::Relaxed);
    }
}
