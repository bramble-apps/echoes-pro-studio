//! Automation in the Audio Track Editor (Logic Pro 13, "Use automation in the Audio Track
//! Editor"): A shows or hides the automation lanes over the region; at the editor's left the
//! Automation inspector (Automation On/Off, the Track / Region switch, Cycle Through, the
//! Parameter pop-up, the Value slider and field). Everything here edits the same data as the
//! track header and the Tracks area lanes (`AutoMode`, the shown parameter, the region view,
//! the lanes and `RegionExt.automation`), so the controls are linked.

#[allow(unused_imports)]
use crate::menuscroll::{PopupFit as _, ResponseFit as _, UiFit as _};
use egui::{pos2, vec2, Align2, Color32, Rect, Sense, Stroke};

use crate::app::App;
use crate::automation::{self, AutoMode, Key};
use crate::look;

pub const COMMANDS: &[&str] = &["Show/Hide Automation"];

/// Width of the Automation inspector (0 while automation is hidden in the editor).
pub fn inspector_w(app: &App) -> f32 {
    if app.audio_edit.show_automation { 150.0 } else { 0.0 }
}

/// A shows or hides automation in the Audio Track Editor.
pub fn toggle(app: &mut App) {
    app.audio_edit.show_automation = !app.audio_edit.show_automation;
}

pub fn command(app: &mut App, name: &str) -> bool {
    if name == "Show/Hide Automation" {
        toggle(app);
        return true;
    }
    false
}

/// Automation On/Off: the track's automation (its lanes and its regions') plays or not.
pub fn is_on(app: &App, t: usize) -> bool {
    automation::mode(app, t) != AutoMode::Off
}

pub fn set_on(app: &mut App, t: usize, on: bool) {
    if is_on(app, t) == on {
        return;
    }
    app.checkpoint("Automation On/Off");
    if on {
        let m = app.audio_edit.ate_prev_mode.remove(&t).unwrap_or(AutoMode::Read);
        app.auto_mode.insert(t, m);
    } else {
        app.audio_edit.ate_prev_mode.insert(t, automation::mode(app, t));
        app.auto_mode.insert(t, AutoMode::Off);
    }
    app.load_engine();
}

/// The Automation button: track automation <-> region automation (the header's button).
pub fn region_view(app: &App, t: usize) -> bool {
    app.ax.region_view.contains(&t)
}

pub fn switch_view(app: &mut App, t: usize) {
    crate::autoext::toggle_region_view(app, t);
}

/// The parameters with automation, in order: the track's lanes, or the region's.
pub fn curves(app: &App, t: usize, r: usize) -> Vec<Key> {
    let Some(tr) = app.project.as_ref().and_then(|p| p.tracks.get(t)) else { return Vec::new() };
    let lanes: &[lg_core::project::AutoLane] = if region_view(app, t) { tr.regions.get(r).map_or(&[], |x| &x.ext.automation) } else { &tr.automation };
    let mut out: Vec<Key> = Vec::new();
    for l in lanes.iter().filter(|l| !l.points.is_empty()) {
        let k = Key::of(l).abs();
        if !out.contains(&k) {
            out.push(k);
        }
    }
    out
}

/// Cycle Through: the next existing automation curve of the track (or region).
pub fn cycle(app: &mut App, t: usize, r: usize) -> bool {
    let ks = curves(app, t, r);
    if ks.is_empty() {
        return false;
    }
    let cur = automation::shown(app, t).abs();
    let next = ks.iter().position(|k| *k == cur).map_or(0, |i| (i + 1) % ks.len());
    automation::show_key(app, t, ks[next]);
    true
}

fn val_id(t: usize, k: Key) -> String {
    format!("{t}:{k:?}")
}

/// The Value slider's value (0-127) for the shown parameter: the curve's value at the playhead
/// when it has points, else the parameter as set.
pub fn value(app: &App, t: usize, r: usize, k: Key) -> f32 {
    let tick = app.position();
    let (pts, at): (Vec<(u32, u8)>, f64) = if region_view(app, t) {
        match app.project.as_ref().and_then(|p| p.tracks.get(t)).and_then(|tr| tr.regions.get(r)) {
            Some(x) => (crate::autoext::region_points(x, crate::autoext::RKind::Lane(k)), tick - x.start as f64),
            None => (Vec::new(), tick),
        }
    } else {
        (automation::lane_of(app, t, k).map(|l| l.points.clone()).unwrap_or_default(), tick)
    };
    if let Some(v) = automation::value_at(&pts, at.max(0.0) as u32) {
        return v;
    }
    app.audio_edit.ate_vals.get(&val_id(t, k)).copied().unwrap_or_else(|| automation::current_value(app, t, k))
}

/// The Value slider moved to `v` (0-127): the parameter takes it (the channel strip's fader or
/// pan on Volume / Pan) and, in Touch, Latch or Write while playing, it's written as automation.
/// Returns true when automation was written.
pub fn set_value(app: &mut App, t: usize, k: Key, v: f32) -> bool {
    let v = v.clamp(0.0, 127.0);
    app.audio_edit.ate_vals.insert(val_id(t, k), v);
    if k.plugin.is_none() && !k.rel {
        let cur = app.project.as_ref().and_then(|p| p.tracks.get(t)).map(|x| (x.volume_db, x.pan, x.mute, x.solo));
        if let Some((vol, pan, m, s)) = cur {
            match k.param {
                automation::VOLUME => crate::mixstate::set_values(app, t, (automation::logic_to_db(v), pan, m, s)),
                automation::PAN => crate::mixstate::set_values(app, t, (vol, (v - 64.0) / 63.0, m, s)),
                _ => {}
            }
            app.sync_mix();
        }
    }
    let before = automation::lane_of(app, t, k).map_or(0, |l| l.points.len());
    let wrote = writes(app, t);
    automation::record_key(app, t, k, v);
    let after = automation::lane_of(app, t, k).map_or(0, |l| l.points.len());
    app.dirty = true;
    wrote && app.playing() && (after != before || after > 0)
}

/// True in Touch, Latch or Write (the modes the Value slider writes in).
pub fn writes(app: &App, t: usize) -> bool {
    matches!(automation::mode(app, t), AutoMode::Touch | AutoMode::Latch | AutoMode::Write)
}

fn button(ui: &mut egui::Ui, r: Rect, id: egui::Id, on: bool, tip: &str, icon: &str) -> bool {
    let resp = ui.interact(r, id, Sense::click()).on_hover_text(tip);
    let p = ui.painter();
    p.rect_filled(r, 4.0, if on { Color32::from_rgb(0x3c, 0x7c, 0xd8) } else if resp.hovered() { look::button_on() } else { look::group_bg() });
    crate::glyphs::paint(p, r, icon, 13.0, if on { Color32::WHITE } else { look::text_dim() });
    resp.clicked()
}

/// The Automation inspector at the editor's left, for region `r` of track `t`.
pub fn inspector(app: &mut App, ui: &mut egui::Ui, area: Rect, t: usize, r: usize) {
    let p = ui.painter_at(area);
    p.rect_filled(area, 0.0, look::group_bg().gamma_multiply(0.6));
    p.vline(area.max.x - 0.5, area.y_range(), Stroke::new(1.0, Color32::from_black_alpha(90)));
    let id = ui.scope_id().with(("ateauto", t, r));
    let x0 = area.min.x + 8.0;
    let w = area.width() - 16.0;
    let mut y = area.min.y + 10.0;
    let label = |y: f32, s: &str| p.text(pos2(x0, y), Align2::LEFT_TOP, s, look::regular(11.0), look::text_dim());
    label(y, "Automation");
    y += 16.0;
    // On/Off, Track / Region, Cycle Through
    let bw = (w - 8.0) / 3.0;
    let b = |k: f32| Rect::from_min_size(pos2(x0 + k * (bw + 4.0), y), vec2(bw, 22.0));
    if button(ui, b(0.0), id.with("on"), is_on(app, t), "Automation On/Off (the track's and its regions' automation)", crate::glyphs::ph::POWER) {
        let on = !is_on(app, t);
        set_on(app, t, on);
    }
    let reg = region_view(app, t);
    if button(ui, b(1.0), id.with("view"), reg, if reg { "Region automation (click: track automation)" } else { "Track automation (click: region automation)" }, crate::glyphs::ph::LINE_SEGMENTS) {
        switch_view(app, t);
    }
    if button(ui, b(2.0), id.with("cycle"), false, "Cycle Through the existing automation curves", crate::glyphs::ph::ARROWS_HORIZONTAL) {
        cycle(app, t, r);
    }
    y += 32.0;
    // the mode (as the header's pop-up)
    label(y, "Mode");
    y += 15.0;
    let mr = Rect::from_min_size(pos2(x0, y), vec2(w, 20.0));
    let (ml, bg, fg) = automation::mode_look(app, t);
    let mresp = ui.interact(mr, id.with("mode"), Sense::click());
    p.rect_filled(mr, 4.0, bg);
    p.text(mr.center(), Align2::CENTER_CENTER, ml, look::semibold(10.5), fg);
    let m = automation::mode(app, t);
    egui::Popup::menu(&mresp).show_fit(|ui| {
        ui.set_min_width(160.0);
        for x in AutoMode::ALL {
            if ui.add(egui::Button::selectable(x == m, x.name())).clicked() {
                crate::autoext::set_mode(app, t, x);
                ui.close();
            }
        }
    });
    y += 28.0;
    // the Parameter pop-up
    label(y, "Parameter");
    y += 15.0;
    let key = automation::shown(app, t);
    let pr = Rect::from_min_size(pos2(x0, y), vec2(w, 20.0));
    let presp = ui.interact(pr, id.with("param"), Sense::click());
    p.rect_filled(pr, 4.0, look::group_bg());
    p.with_clip_rect(pr).text(pos2(pr.min.x + 6.0, pr.center().y), Align2::LEFT_CENTER, format!("{} ⌄", automation::key_name(app, t, key)), look::regular(10.5), look::text());
    egui::Popup::menu(&presp).show_fit(|ui| automation::param_menu(app, ui, t, key, &mut |app, k| automation::show_key(app, t, k)));
    y += 28.0;
    // the Value slider and field
    label(y, "Value");
    y += 15.0;
    let key = automation::shown(app, t);
    let mut v = value(app, t, r, key);
    let sr = Rect::from_min_size(pos2(x0, y), vec2(w - 46.0, 20.0));
    let fr = Rect::from_min_size(pos2(x0 + w - 42.0, y), vec2(42.0, 20.0));
    let resp = ui.interact(sr, id.with("val"), Sense::click_and_drag());
    let track = Rect::from_min_max(pos2(sr.min.x + 4.0, sr.center().y - 1.5), pos2(sr.max.x - 4.0, sr.center().y + 1.5));
    let f = (v / 127.0).clamp(0.0, 1.0);
    let tx = track.min.x + track.width() * f;
    p.rect_filled(track, 1.5, look::group_bg());
    p.rect_filled(Rect::from_min_max(track.min, pos2(tx, track.max.y)), 1.5, look::accent());
    p.circle_filled(pos2(tx, sr.center().y), 6.0, Color32::from_gray(0xe8));
    if resp.drag_started() && writes(app, t) {
        app.checkpoint("Automation Value");
    }
    if resp.dragged() || resp.clicked() {
        if let Some(pos) = resp.interact_pointer_pos() {
            v = ((pos.x - track.min.x) / track.width().max(1.0) * 127.0).clamp(0.0, 127.0);
            set_value(app, t, key, v);
        }
    }
    p.rect_filled(fr, 3.0, look::lcd_bg());
    p.text(fr.center(), Align2::CENTER_CENTER, automation::key_label(app, t, key, v.round()), look::regular(10.5), look::text());
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::automation::{Key, PAN, VOLUME};

    fn app_with_audio() -> App {
        let mut app = crate::tm::test_app();
        let p = app.project.as_mut().unwrap();
        p.tracks.truncate(0);
        let mut tr = lg_core::Track::new("Audio", lg_core::TrackKind::Audio);
        tr.regions.push(lg_core::Region { name: "r".into(), start: 0, length: 3840, notes: Vec::new(), audio: Some(lg_core::project::AudioRef { file: "x.wav".into(), seconds: 4.0 }), muted: false, source: None, origin: None, props: Default::default(), ext: Default::default() });
        p.tracks.push(tr);
        app.after_edit();
        app
    }

    #[test]
    fn a_shows_and_hides() {
        let mut app = app_with_audio();
        assert!(!app.audio_edit.show_automation && inspector_w(&app) == 0.0);
        assert!(command(&mut app, "Show/Hide Automation"));
        assert!(app.audio_edit.show_automation && inspector_w(&app) > 0.0);
        assert!(command(&mut app, "Show/Hide Automation"));
        assert!(!app.audio_edit.show_automation);
        assert!(COMMANDS.contains(&"Show/Hide Automation"));
    }

    #[test]
    fn on_off_is_the_header_mode() {
        let mut app = app_with_audio();
        automation::show_key(&mut app, 0, Key::channel(VOLUME));
        app.auto_mode.insert(0, AutoMode::Latch);
        set_on(&mut app, 0, false);
        assert_eq!(automation::mode(&app, 0), AutoMode::Off);
        assert!(!is_on(&app, 0));
        set_on(&mut app, 0, true);
        assert_eq!(automation::mode(&app, 0), AutoMode::Latch, "back to the mode it had");
    }

    #[test]
    fn switch_shares_the_headers_region_view() {
        let mut app = app_with_audio();
        assert!(!region_view(&app, 0));
        switch_view(&mut app, 0);
        assert!(app.ax.region_view.contains(&0));
        switch_view(&mut app, 0);
        assert!(!app.ax.region_view.contains(&0));
    }

    #[test]
    fn cycle_goes_to_the_next_existing_curve() {
        let mut app = app_with_audio();
        assert!(!cycle(&mut app, 0, 0), "no curves: nothing to cycle");
        {
            let tr = &mut app.project.as_mut().unwrap().tracks[0];
            tr.automation.push(lg_core::project::AutoLane { param: VOLUME, points: vec![(0, 90), (960, 40)], ..Default::default() });
            tr.automation.push(lg_core::project::AutoLane { param: PAN, points: vec![(0, 64)], ..Default::default() });
            tr.automation.push(lg_core::project::AutoLane { param: 3, points: vec![], ..Default::default() });
        }
        automation::show_key(&mut app, 0, Key::channel(VOLUME));
        assert_eq!(curves(&app, 0, 0).len(), 2);
        assert!(cycle(&mut app, 0, 0));
        assert_eq!(automation::shown(&app, 0).param, PAN, "the header shows it too");
        assert!(cycle(&mut app, 0, 0));
        assert_eq!(automation::shown(&app, 0).param, VOLUME);
    }

    #[test]
    fn cycle_in_region_view_uses_the_regions_curves() {
        let mut app = app_with_audio();
        app.project.as_mut().unwrap().tracks[0].automation.push(lg_core::project::AutoLane { param: VOLUME, points: vec![(0, 90)], ..Default::default() });
        app.project.as_mut().unwrap().tracks[0].regions[0].ext.automation.push(lg_core::project::AutoLane { param: PAN, points: vec![(0, 20)], ..Default::default() });
        switch_view(&mut app, 0);
        assert_eq!(curves(&app, 0, 0), vec![Key::channel(PAN)]);
        automation::show_key(&mut app, 0, Key::channel(VOLUME));
        assert!(cycle(&mut app, 0, 0));
        assert_eq!(automation::shown(&app, 0).param, PAN);
    }

    #[test]
    fn value_slider_moves_the_fader_and_reads_the_curve() {
        let mut app = app_with_audio();
        let k = Key::channel(VOLUME);
        assert!(!set_value(&mut app, 0, k, 100.0), "Read: nothing written");
        let db = app.project.as_ref().unwrap().tracks[0].volume_db;
        assert!((db - automation::logic_to_db(100.0)).abs() < 1e-3, "the channel strip's fader follows");
        assert!((value(&app, 0, 0, k) - 100.0).abs() < 1.0);
        assert!(automation::lane_of(&app, 0, k).is_none_or(|l| l.points.is_empty()));
        // with a curve, the field shows the curve's value at the playhead
        app.project.as_mut().unwrap().tracks[0].automation.push(lg_core::project::AutoLane { param: VOLUME, points: vec![(0, 30)], ..Default::default() });
        assert_eq!(value(&app, 0, 0, k), 30.0);
    }

    #[test]
    fn value_slider_writes_while_playing_in_touch_latch_write() {
        let mut app = app_with_audio();
        let k = Key::channel(VOLUME);
        {
            let mut e = app.engine.lock().unwrap();
            e.playing = true;
            e.pos = 480.0;
        }
        app.auto_mode.insert(0, AutoMode::Read);
        set_value(&mut app, 0, k, 80.0);
        assert!(automation::lane_of(&app, 0, k).is_none_or(|l| l.points.is_empty()), "Read writes nothing");
        for m in [AutoMode::Touch, AutoMode::Latch, AutoMode::Write] {
            app.project.as_mut().unwrap().tracks[0].automation.clear();
            app.auto_mode.insert(0, m);
            assert!(set_value(&mut app, 0, k, 80.0), "{m:?}");
            let l = automation::lane_of(&app, 0, k).expect("lane written");
            assert!(l.points.len() == 1 && l.points[0].1 == 80 && l.points[0].0 >= 480, "{m:?}: {:?}", l.points);
        }
    }

    #[test]
    fn writes_only_in_touch_latch_write() {
        let mut app = app_with_audio();
        for (m, w) in [(AutoMode::Off, false), (AutoMode::Read, false), (AutoMode::Touch, true), (AutoMode::Latch, true), (AutoMode::Write, true)] {
            app.auto_mode.insert(0, m);
            assert_eq!(writes(&app, 0), w, "{m:?}");
        }
    }
}
