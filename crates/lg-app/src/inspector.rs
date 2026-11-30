//! The Inspector (I), as Logic's: "Region:" with the region's playback parameters (Mute, Loop,
//! Quantize, Q-Swing, Transpose, Fine Tune, Velocity, Dynamics, Gate Time, Delay), "Track:" with
//! the track's (Channel, Freeze Mode, Transpose, Velocity, Delay, Key and Velocity Limits, No
//! Transpose), each opening and closing with its header; under them two channel strips: the
//! selected track's and the one it plays into (Stereo Out).

#[allow(unused_imports)]
use crate::menuscroll::{PopupFit as _, ResponseFit as _, UiFit as _};
use egui::{pos2, vec2, Align2, Color32, Rect, Stroke};

use crate::app::App;
use crate::look;
use crate::widgets;

pub(crate) const ROW: f32 = 22.0;

pub const QUANTIZE: &[(&str, u32)] = &[
    ("Off", 0),
    ("1/1 Note", 3840),
    ("1/2 Note", 1920),
    ("1/4 Note", 960),
    ("1/8 Note", 480),
    ("1/16 Note", 240),
    ("1/32 Note", 120),
    ("1/64 Note", 60),
    ("1/2 Triplet", 1280),
    ("1/4 Triplet", 640),
    ("1/8 Triplet", 320),
    ("1/16 Triplet", 160),
    ("1/32 Triplet", 80),
];

pub(crate) fn label(p: &egui::Painter, area: Rect, y: f32, text: &str) {
    p.text(pos2(area.min.x + 14.0, y + ROW / 2.0), Align2::LEFT_CENTER, text, look::regular(12.0), look::text_dim());
}

pub(crate) fn slot_rect(area: Rect, y: f32) -> Rect {
    Rect::from_min_max(pos2(area.min.x + area.width() * 0.48, y + 2.0), pos2(area.max.x - 8.0, y + ROW - 2.0))
}

pub fn show(app: &mut App, ui: &mut egui::Ui, area: Rect) {
    // (with the Score shown: the Score inspector, scoreinsp.rs)
    if crate::scoreinsp::active(app, ui.ctx()) {
        crate::scoreinsp::show(app, ui, area);
        return;
    }
    let p = ui.painter_at(area);
    p.rect_filled(area, 0.0, look::pane_bg());
    // (its right edge: the window's 2 pt black seam, app.rs)
    let mut y = area.min.y;
    let track_name = app.selected_track.and_then(|t| app.project.as_ref()?.tracks.get(t)).map(|t| t.name.clone());
    // (Live Loops cells selected: the Cell inspector in the Region inspector's place)
    if crate::cellinsp::active(app) {
        y = crate::cellinsp::show(app, ui, area, y);
    } else if crate::celldefaults::active(app) {
        y = crate::celldefaults::show(app, ui, area, y);
    } else {
        // (a movie open: the collapsed Movie area at the top)
        y = crate::videosync::inspector_area(app, ui, area, y);
        // the Region part (Logic 13's groups, every selected region, the defaults): regionparams.rs
        y = crate::regionparams::inspector(app, ui, area, y);
    }
    let hr = Rect::from_min_size(pos2(area.min.x, y), vec2(area.width(), 32.0));
    // (a click on the name types a new one; Return renames the track)
    let edit_id = ui.scope_id().with("insp-track-rename");
    let editing: Option<(usize, String)> = ui.data(|d| d.get_temp(edit_id));
    if let Some((et, mut text)) = editing {
        let name_r = Rect::from_min_max(pos2(hr.min.x + 60.0, hr.min.y + 4.0), pos2(hr.max.x - 30.0, hr.max.y - 4.0));
        let te = ui.put(name_r, egui::TextEdit::singleline(&mut text).font(crate::look::regular(13.0)));
        widgets::focus_once(ui, &te);
        if te.lost_focus() {
            if !ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                crate::buildefacts::rename_track(app, et, &text);
            }
            ui.data_mut(|d| d.remove::<(usize, String)>(edit_id));
        } else {
            ui.data_mut(|d| d.insert_temp(edit_id, (et, text)));
        }
    } else if widgets::disclosure(ui, hr, ui.scope_id().with("insp-track"), "Track:", track_name.as_deref().unwrap_or(""), app.inspector_track_open) {
        let on_name = ui.input(|i| i.pointer.interact_pos()).is_some_and(|pp| pp.x > hr.min.x + 60.0 && pp.x < hr.max.x - 30.0);
        match (on_name, app.selected_track, track_name.clone()) {
            (true, Some(t), Some(n)) => {
                ui.data_mut(|d| d.insert_temp(edit_id, (t, n)));
            }
            _ => { app.inspector_track_open = !app.inspector_track_open; }
        }
    }
    y += 33.0;
    if app.inspector_track_open {
        if let Some(t) = app.selected_track {
            y = track_rows(app, ui, area, y, t);
        }
    }
    // the two channel strips
    let strips = Rect::from_min_max(pos2(area.min.x, y + 6.0), pos2(area.max.x - 1.0, area.max.y - 4.0));
    if strips.height() > 260.0 {
        // (Logic: a light 1 pt #404040 line between the two strips, not a black one)
        p.vline(strips.center().x, strips.y_range(), Stroke::new(1.0, if kn_ui::theme::is_light() { look::line() } else { kn_ui::theme::tint(Color32::from_gray(0x40)) }));
        let w = strips.width() / 2.0;
        // (in a scope of their own: the Mixer shows the same strips, with the same ids)
        ui.scope_builder(egui::UiBuilder::new().id_salt("inspector-strips").max_rect(strips), |ui| {
            let pair = app.selected_track.filter(|t| app.project.as_ref().is_some_and(|p| *t < p.tracks.len())).and_then(|t| app.project.as_ref().map(|p| crate::trackbasics::inspector_pair(&p.tracks, t)));
            if let Some(t) = pair.map(|x| x.0) {
                let left = Rect::from_min_size(strips.min + vec2(4.0, 0.0), vec2(w - 8.0, strips.height()));
                app.brf.in_inspector = true;
                crate::mixer::track_strip(app, ui, left, t);
                app.brf.in_inspector = false;
            }
            let right = Rect::from_min_size(strips.min + vec2(w + 4.0, 0.0), vec2(w - 8.0, strips.height()));
            // (a shift-click on the left strip's Output, Send or VCA slot shows that strip here)
            let chosen = app.tm.mx.insp_right.filter(|(t, _)| Some(*t) == app.selected_track).map(|x| x.1);
            match chosen {
                Some(s) if s >= crate::mixstate::VCA && s != crate::mixstate::MASTER => crate::mixer::vca_strip(app, ui, right, s - crate::mixstate::VCA),
                Some(s) if (crate::mixer::AUX..crate::mixstate::VCA).contains(&s) => crate::mixer::aux_strip(app, ui, right, s - crate::mixer::AUX),
                _ => match pair.and_then(|x| x.1) {
                    Some(m) => crate::mixer::track_strip(app, ui, right, m),
                    None => crate::mixer::output_strip(app, ui, right),
                },
            }
        });
    }
}

fn signed(v: f32) -> String {
    if v == 0.0 { String::new() } else { format!("{v:+.0}") }
}

fn track_rows(app: &mut App, ui: &mut egui::Ui, area: Rect, mut y: f32, t: usize) -> f32 {
    let p = ui.painter().clone();
    let mut tp = app.track_props.get(&t).copied().unwrap_or_default();
    let id = ui.scope_id().with(("trk", t));
    let mut changed = false;
    let value = |p: &egui::Painter, y: f32, text: String| {
        p.text(pos2(slot_rect(area, y).max.x - 4.0, y + ROW / 2.0), Align2::RIGHT_CENTER, text, look::regular(12.0), look::text());
    };
    label(&p, area, y, "Channel");
    let audio = app.project.as_ref().and_then(|p| p.tracks.get(t)).is_some_and(|tr| tr.kind == lg_core::TrackKind::Audio);
    value(&p, y, format!("{} {}", if audio { "Audio" } else { "Inst" }, t + 1));
    y += ROW;
    y = crate::trackops::inspector_rows(app, ui, area, y, t);
    // (Delay is kept in ticks and in milliseconds, each on its own; the row's pop-up picks the unit)
    let mpt = (60_000.0 / app.tempo().max(1.0) / lg_core::events::PPQ as f64) as f32;
    let in_ms = tp.delay_in_ms;
    let delay_row: (&str, f32, f32, f32) = if in_ms { ("Delay (ms)", tp.delay_ms, -3840.0 * mpt, 3840.0 * mpt) } else { ("Delay", tp.delay as f32, -3840.0, 3840.0) };
    let rows: [(&str, f32, f32, f32); 3] = [("Transpose", tp.transpose as f32, -96.0, 96.0), ("Velocity", tp.velocity as f32, -99.0, 99.0), delay_row];
    for (i, (name, mut v, min, max)) in rows.into_iter().enumerate() {
        label(&p, area, y, name);
        if widgets::value_slot(ui, slot_rect(area, y), id.with(("v", i)), &mut v, min, max, 0.0, if i == 2 && !in_ms { 10.0 } else { 1.0 }, &signed) {
            changed = true;
            match i {
                0 => tp.transpose = v as i8,
                1 => tp.velocity = v as i8,
                _ if in_ms => tp.delay_ms = v,
                _ => tp.delay = v as i32,
            }
        }
        if i == 0 {
            // the track's transposition in octaves: the row's pop-up (as Logic's ±12 steps)
            let row = Rect::from_min_size(pos2(area.min.x, y), vec2(area.width(), ROW));
            ui.interact(row, id.with("tr-oct"), egui::Sense::click()).context_menu_fit(|ui| {
                for o in [3i8, 2, 1, 0, -1, -2, -3] {
                    if ui.add(egui::Button::selectable(tp.transpose == o * 12, format!("{:+} (Octave {:+})", o * 12, o))).clicked() {
                        tp.transpose = o * 12;
                        changed = true;
                        ui.close();
                    }
                }
            });
        }
        if i == 2 {
            let row = Rect::from_min_size(pos2(area.min.x, y), vec2(area.width(), ROW));
            ui.interact(row, id.with("delay-unit"), egui::Sense::click()).context_menu_fit(|ui| {
                if ui.button(if in_ms { "Show in Ticks" } else { "Show in Milliseconds" }).clicked() {
                    tp.delay_in_ms = !in_ms;
                    changed = true;
                    ui.close();
                }
            });
        }
        y += ROW;
    }
    let pair = |ui: &mut egui::Ui, y: f32, key: &str, (lo, hi): (u8, u8), min: f32, max: f32, shown: &dyn Fn(f32) -> String| -> Option<(u8, u8)> {
        let sr = slot_rect(area, y);
        let half = sr.width() / 2.0;
        let (mut a, mut b) = (lo as f32, hi as f32);
        let c1 = widgets::value_slot(ui, Rect::from_min_size(sr.min, vec2(half, sr.height())), id.with((key, 0)), &mut a, min, max, min, 1.0, shown);
        let c2 = widgets::value_slot(ui, Rect::from_min_size(sr.min + vec2(half, 0.0), vec2(half, sr.height())), id.with((key, 1)), &mut b, min, max, max, 1.0, shown);
        (c1 || c2).then_some((a as u8, b as u8))
    };
    label(&p, area, y, "Key Limit");
    if let Some(v) = pair(ui, y, "key", tp.key_limit, 0.0, 127.0, &|v| crate::app::note_name(v as u8)) {
        tp.key_limit = v;
        changed = true;
    }
    y += ROW;
    label(&p, area, y, "Vel Limit");
    if let Some(v) = pair(ui, y, "vel", tp.vel_limit, 1.0, 127.0, &|v| format!("{v:.0}")) {
        tp.vel_limit = v;
        changed = true;
    }
    y += ROW;
    label(&p, area, y, "No Transpose");
    changed |= widgets::check_slot(ui, slot_rect(area, y), id.with("notr"), &mut tp.no_transpose);
    y += ROW;
    if !audio {
        y = crate::artic::inspector_row(app, ui, &p, area, y, t);
        // (MPE for instruments without Logic's MIDI Mono Mode, and SoundFont tracks: mpe.rs)
        y = crate::mpe::inspector_rows(app, ui, area, y, t);
    }
    if changed {
        app.checkpoint("Track Parameter");
        let before = app.track_props.get(&t).copied().unwrap_or_default();
        app.track_props.insert(t, tp);
        // (several tracks of this type selected: the changed parameter on all of them)
        crate::tracksel::spread_props(app, t, before, tp);
        app.after_edit();
    }
    y += 4.0;
    p.hline(area.x_range(), y, Stroke::new(1.0, look::line()));
    y + 1.0
}
