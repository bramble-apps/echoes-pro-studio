//! The Ringshifter window in its six sections: Mode, Oscillator, Delay, Envelope Follower, LFO
//! (with the waveform) and Output. The Delay Time is a frequency in Hz while free; with Delay
//! Sync on it is a note value (straight, triplet and dotted) in a pop-up.

use egui::{Align2, Color32, Sense, Stroke, pos2, vec2};
use lg_dsp::Param;

use crate::fxviews::{rows, v};
use crate::look;

type Set = Vec<(u32, f32)>;

fn ids(params: &[Param], names: &[&str]) -> Vec<u32> {
    names.iter().filter_map(|n| params.iter().find(|p| p.name == *n).map(|p| p.id)).collect()
}

fn section(ui: &mut egui::Ui, title: &str, body: impl FnOnce(&mut egui::Ui)) {
    crate::keyswin::group(ui, title, |ui| {
        ui.set_width(ui.available_width());
        body(ui)
    });
    ui.add_space(6.0);
}

pub fn view(ui: &mut egui::Ui, params: &[Param], values: &[f32], set: &mut Set) {
    let by = |n: &str| params.iter().position(|p| p.name == n).map_or(0.0, |i| values[i]);
    section(ui, "Mode", |ui| set.extend(rows(ui, params, values, &ids(params, &["Mode"]), "rs-mode")));
    section(ui, "Oscillator", |ui| set.extend(rows(ui, params, values, &ids(params, &["Frequency", "Scaling", "Osc Env Follow", "Osc LFO"]), "rs-osc")));
    section(ui, "Delay", |ui| {
        let synced = by("Delay Sync") >= 0.5;
        set.extend(rows(ui, params, values, &ids(params, &["Delay Sync"]), "rs-dsync"));
        if synced {
            // the note value: straight, triplet and dotted
            if let Some(np) = params.iter().find(|p| p.name == "Delay Note") {
                let list = crate::delayview::note_list();
                let names: Vec<&str> = list.iter().map(|x| x.2.as_str()).collect();
                let cur = crate::delayview::nearest(&list, v(params, values, np.id));
                let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 24.0), Sense::hover());
                ui.painter().text(pos2(r.min.x + 100.0, r.center().y), Align2::RIGHT_CENTER, "Delay Time", look::regular(12.0), look::text_dim());
                let sr = egui::Rect::from_min_size(pos2(r.min.x + 112.0, r.min.y + 2.0), vec2(120.0, 20.0));
                ui.painter().rect_filled(sr, 3.0, look::lcd_bg());
                if let Some(k) = crate::widgets::choice_slot(ui, sr, ui.scope_id().with("rs-note"), cur, &names) {
                    set.push((np.id, list[k].0));
                }
            }
        } else {
            set.extend(rows(ui, params, values, &ids(params, &["Delay Time"]), "rs-dtime"));
        }
        set.extend(rows(ui, params, values, &ids(params, &["Delay Level", "Feedback"]), "rs-delay"));
    });
    section(ui, "Envelope Follower", |ui| set.extend(rows(ui, params, values, &ids(params, &["Env Follower", "Sensitivity", "Env Attack", "Env Decay"]), "rs-env")));
    section(ui, "LFO", |ui| {
        // the waveform
        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 60.0), Sense::hover());
        let p = ui.painter().with_clip_rect(r);
        p.rect_filled(r, 4.0, look::lcd_bg());
        let (sym, sm) = (by("LFO Symmetry") / 100.0, by("LFO Smooth") / 100.0);
        let col = if by("LFO") >= 0.5 { Color32::from_rgb(0x4c, 0xd9, 0x64) } else { look::text_dim() };
        p.line_segment([pos2(r.min.x, r.center().y), pos2(r.max.x, r.center().y)], Stroke::new(1.0, Color32::from_white_alpha(20)));
        let pts: Vec<egui::Pos2> = (0..=200)
            .map(|i| {
                let q = (i as f32 / 100.0).fract();
                let t = if q < sym.max(0.01) { 2.0 * q / sym.max(0.01) - 1.0 } else { 1.0 - 2.0 * (q - sym) / (1.0 - sym).max(0.01) };
                let y = t * (1.0 - sm) + (0.5 * std::f32::consts::PI * t).sin() * sm;
                pos2(r.min.x + 10.0 + (r.width() - 20.0) * i as f32 / 200.0, r.center().y - y * (r.height() * 0.5 - 8.0))
            })
            .collect();
        p.add(egui::Shape::line(pts, Stroke::new(1.5, col)));
        set.extend(rows(ui, params, values, &ids(params, &["LFO", "LFO Rate", "LFO Sync", "LFO Symmetry", "LFO Smooth"]), "rs-lfo"));
    });
    section(ui, "Output", |ui| set.extend(rows(ui, params, values, &ids(params, &["Dry/Wet", "Stereo Width", "Mix Env Follow", "Mix LFO"]), "rs-out")));
    // (the extended parameters, Delay Low / High Cut, sit behind the footer's disclosure arrow)
}
