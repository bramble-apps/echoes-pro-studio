//! EVOC 20 Filterbank and EVOC 20 TrackOscillator windows.
//!
//! Filterbank: the Formant Filter in the centre (a blue bar across the top for the frequency range,
//! silver handles at its ends for Low and High, drag the bar to move the whole range; numeric
//! fields below set Low and High separately; bank A's faders blue above, bank B's green below:
//! drag across a row to draw a level curve), Modulation at the bottom (the Shift LFO on the left,
//! the Fade LFO on the right) and Output on the right. An LFO Rate field has tempo-synced note
//! values on its left side and free values, in Hz, on its right.
//!
//! TrackOscillator: seven sections (Analysis In, U/V Detection, Synthesis In, Tracking Oscillator,
//! Formant Filter, LFO, Output). Bands is a field you drag vertically; the Root field is dragged
//! vertically, or double-clicked to type a key (C to B); the green Scale field opens the scale
//! and chord menu.

use egui::{Align2, Color32, Rect, Sense, Stroke, pos2, vec2};
use lg_dsp::Param;

use crate::fxviews::{rows, v};
use crate::look;

type Set = Vec<(u32, f32)>;

const BLUE: Color32 = Color32::from_rgb(0x3a, 0x9c, 0xf6);
const GREEN: Color32 = Color32::from_rgb(0x4c, 0xd9, 0x64);
const SILVER: Color32 = Color32::from_rgb(0xc8, 0xcc, 0xd2);

fn find<'a>(params: &'a [Param], name: &str) -> Option<&'a Param> {
    params.iter().find(|p| p.name == name)
}

fn val(params: &[Param], values: &[f32], name: &str) -> f32 {
    params.iter().position(|p| p.name == name).map_or(0.0, |i| values[i])
}

fn id_of(params: &[Param], name: &str) -> u32 {
    find(params, name).map_or(u32::MAX, |p| p.id)
}

fn section(ui: &mut egui::Ui, title: &str, body: impl FnOnce(&mut egui::Ui)) {
    crate::keyswin::group(ui, title, |ui| {
        ui.set_width(ui.available_width());
        body(ui)
    });
    ui.add_space(6.0);
}

/// Numeric fields you drag (up / down), a name above each.
fn fields(ui: &mut egui::Ui, params: &[Param], values: &[f32], names: &[&str], set: &mut Set) {
    let w = ((ui.available_width() - 8.0 * (names.len() as f32 - 1.0)) / names.len() as f32).clamp(40.0, 110.0);
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 38.0), Sense::hover());
    for (k, n) in names.iter().enumerate() {
        let Some(prm) = find(params, n) else { continue };
        let mut x = val(params, values, n);
        let c = Rect::from_min_size(pos2(r.min.x + k as f32 * (w + 8.0), r.min.y), vec2(w, 38.0));
        ui.painter().text(pos2(c.center().x, c.min.y), Align2::CENTER_TOP, prm.name, look::regular(10.0), look::text_dim());
        let slot = Rect::from_min_max(pos2(c.min.x, c.min.y + 16.0), c.max);
        ui.painter().rect_filled(slot, 3.0, look::lcd_bg());
        let p2 = prm.clone();
        let step = if matches!(p2.unit, lg_dsp::Unit::Hz) { (p2.max - p2.min) / 400.0 } else { (p2.max - p2.min) / 200.0 };
        if crate::widgets::value_slot(ui, slot, ui.scope_id().with(("evoc-field", prm.id)), &mut x, prm.min, prm.max, prm.default, step, &|t| crate::pluginwin::fmt(&p2, t)) {
            set.push((prm.id, x));
        }
    }
    ui.add_space(4.0);
}

// ---- the rate field --------------------------------------------------------------------------

/// Where the synced notes end and the free Hz values begin along a rate field.
const RATE_SPLIT: f32 = 0.4;

/// A rate (negative: a sync index -26 … -2, positive: Hz 0.01 … 20) as a position 0..1.
pub fn rate_t(r: f32) -> f32 {
    if r < 0.0 {
        RATE_SPLIT * (26.0 - (-r).round().clamp(2.0, 26.0)) / 25.0
    } else {
        RATE_SPLIT + (1.0 - RATE_SPLIT) * ((r.clamp(0.01, 20.0) / 0.01).ln() / 2000f32.ln())
    }
}

/// The rate at a position 0..1 (the left part snaps to the notes).
pub fn t_rate(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    if t < RATE_SPLIT {
        -(26.0 - (t / RATE_SPLIT * 25.0).round()).max(2.0)
    } else {
        0.01 * 2000f32.powf((t - RATE_SPLIT) / (1.0 - RATE_SPLIT))
    }
}

pub fn rate_text(r: f32) -> String {
    if r < 0.0 { lg_fx::util::sync_index_name(r) } else { format!("{r:.2} Hz") }
}

/// The rate field: note values (tempo-synced) at its left, free Hz values at its right.
fn rate_field(ui: &mut egui::Ui, params: &[Param], values: &[f32], name: &str, label: &str, set: &mut Set) {
    let Some(prm) = find(params, name) else { return };
    let x = val(params, values, name);
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 38.0), Sense::hover());
    let p = ui.painter().clone();
    p.text(pos2(r.min.x, r.min.y), Align2::LEFT_TOP, label, look::regular(10.0), look::text_dim());
    let track = Rect::from_min_max(pos2(r.min.x, r.min.y + 16.0), r.max);
    p.rect_filled(track, 3.0, look::lcd_bg());
    let split = track.min.x + track.width() * RATE_SPLIT;
    p.rect_filled(Rect::from_min_max(track.min, pos2(split, track.max.y)), 3.0, look::mix(look::lcd_bg(), BLUE, 0.18));
    p.vline(split, track.y_range(), Stroke::new(1.0, look::line()));
    p.text(pos2(track.min.x + 4.0, track.center().y), Align2::LEFT_CENTER, "synced", look::regular(8.5), look::text_dim());
    p.text(pos2(track.max.x - 4.0, track.center().y), Align2::RIGHT_CENTER, "free", look::regular(8.5), look::text_dim());
    let at = track.min.x + track.width() * rate_t(x);
    p.rect_filled(Rect::from_center_size(pos2(at, track.center().y), vec2(3.0, track.height() - 4.0)), 1.0, GREEN);
    p.text(pos2(at.clamp(track.min.x + 22.0, track.max.x - 22.0), track.min.y + 2.0), Align2::CENTER_TOP, rate_text(x), look::regular(10.5), look::text());
    let resp = ui.interact(track, ui.scope_id().with(("evoc-rate", prm.id)), Sense::click_and_drag());
    if resp.double_clicked() {
        set.push((prm.id, prm.default));
    } else if (resp.dragged() || resp.clicked())
        && let Some(pt) = resp.interact_pointer_pos()
    {
        set.push((prm.id, t_rate((pt.x - track.min.x) / track.width())));
    }
    ui.add_space(4.0);
}

// ---- Filterbank ------------------------------------------------------------------------------

fn f_to_x(r: Rect, f: f32) -> f32 {
    r.min.x + r.width() * ((f.max(20.0) / 20.0).ln() / 1000f32.ln()).clamp(0.0, 1.0)
}
fn x_to_f(r: Rect, x: f32) -> f32 {
    20.0 * 1000f32.powf(((x - r.min.x) / r.width()).clamp(0.0, 1.0))
}

/// The new (low, high) when the blue bar is dragged by `dx` points: the whole range moves
/// (the same ratio), stopping where either end reaches its limit.
pub fn move_range(lo: f32, hi: f32, dx: f32, width: f32, lo_max: f32, hi_min: f32) -> (f32, f32) {
    let k = (dx / width * 1000f32.ln()).exp();
    let (nl, nh) = (lo * k, hi * k);
    if nl < 20.0 || nl > lo_max || nh < hi_min || nh > 20000.0 { (lo, hi) } else { (nl, nh) }
}

fn range_bar(ui: &mut egui::Ui, params: &[Param], values: &[f32], set: &mut Set, lo_name: &str, hi_name: &str) {
    let (Some(lp), Some(hp)) = (find(params, lo_name), find(params, hi_name)) else { return };
    let (lo, hi) = (val(params, values, lo_name), val(params, values, hi_name));
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 26.0), Sense::hover());
    let p = ui.painter().clone();
    p.rect_filled(Rect::from_center_size(r.center(), vec2(r.width(), 4.0)), 2.0, look::lcd_bg());
    let (xl, xh) = (f_to_x(r, lo), f_to_x(r, hi));
    let bar = Rect::from_min_max(pos2(xl, r.center().y - 6.0), pos2(xh, r.center().y + 6.0));
    p.rect_filled(bar, 3.0, BLUE);
    let id = ui.scope_id().with("evoc-range");
    let mid = ui.interact(bar.shrink2(vec2(6.0, 0.0)), id.with("bar"), Sense::drag());
    if mid.dragged() {
        let (nl, nh) = move_range(lo, hi, mid.drag_delta().x, r.width(), lp.max, hp.min);
        if (nl, nh) != (lo, hi) {
            set.push((lp.id, nl));
            set.push((hp.id, nh));
        }
    }
    for (k, (x, prm)) in [(xl, lp), (xh, hp)].into_iter().enumerate() {
        let hr = Rect::from_center_size(pos2(x, r.center().y), vec2(14.0, 20.0));
        let resp = ui.interact(hr, id.with(k), Sense::drag());
        p.rect_filled(Rect::from_center_size(hr.center(), vec2(8.0, 18.0)), 3.0, if resp.hovered() || resp.dragged() { Color32::WHITE } else { SILVER });
        if resp.dragged()
            && let Some(pt) = resp.interact_pointer_pos()
        {
            let f = x_to_f(r, pt.x).clamp(prm.min, prm.max);
            set.push((prm.id, f));
        }
    }
}

/// A row of faders (bands of one bank) drawn left to right: dragging across it sets each fader
/// it passes to the pointer's height, so a sweep draws a curve.
fn fader_bank(ui: &mut egui::Ui, params: &[Param], values: &[f32], set: &mut Set, base: u32, n: usize, col: Color32, label: &str, id: &str) {
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 62.0), Sense::hover());
    let p = ui.painter().clone();
    p.rect_filled(r, 4.0, look::lcd_bg());
    p.text(pos2(r.min.x + 4.0, r.min.y + 2.0), Align2::LEFT_TOP, label, look::semibold(10.0), col);
    let w = r.width() / n.max(1) as f32;
    // (the levels' full scale: 1, or 100 where Logic keeps them in %)
    let full = params.iter().find(|p| p.id == base).map_or(1.0, |p| p.max.max(1e-6));
    let level = |k: usize| set.iter().rev().find(|x| x.0 == base + k as u32).map_or_else(|| v(params, values, base + k as u32), |x| x.1) / full;
    for k in 0..n {
        let lv = level(k).clamp(0.0, 1.0);
        let fr = Rect::from_min_max(pos2(r.min.x + w * k as f32 + 2.0, r.max.y - 3.0 - (r.height() - 8.0) * lv), pos2(r.min.x + w * (k as f32 + 1.0) - 2.0, r.max.y - 3.0));
        p.rect_filled(fr, 2.0, col);
    }
    let rid = ui.scope_id().with(("evoc-bank", id));
    let resp = ui.interact(r, rid, Sense::click_and_drag());
    if resp.dragged() || resp.clicked() {
        if let Some(pt) = resp.interact_pointer_pos() {
            let prev: Option<egui::Pos2> = ui.data(|d| d.get_temp(rid)).filter(|_| resp.dragged());
            let from = prev.unwrap_or(pt);
            for (k, lv) in bank_sweep(r, n, from, pt) {
                set.push((base + k as u32, lv * full));
            }
            ui.data_mut(|d| d.insert_temp(rid, pt));
        }
    } else {
        ui.data_mut(|d| d.remove::<egui::Pos2>(rid));
    }
}

/// The faders a drag from `a` to `b` crosses and the level each takes (the pointer's height at
/// that fader's centre, the line between the two points followed).
pub fn bank_sweep(r: Rect, n: usize, a: egui::Pos2, b: egui::Pos2) -> Vec<(usize, f32)> {
    let w = r.width() / n.max(1) as f32;
    let col = |x: f32| (((x - r.min.x) / w).floor().max(0.0) as usize).min(n.saturating_sub(1));
    let (ka, kb) = (col(a.x), col(b.x));
    let (lo, hi) = (ka.min(kb), ka.max(kb));
    (lo..=hi)
        .map(|k| {
            let cx = r.min.x + w * (k as f32 + 0.5);
            let t = if (b.x - a.x).abs() < 1e-3 { 1.0 } else { ((cx - a.x) / (b.x - a.x)).clamp(0.0, 1.0) };
            let y = a.y + (b.y - a.y) * t;
            (k, ((r.max.y - 3.0 - y) / (r.height() - 8.0)).clamp(0.0, 1.0))
        })
        .collect()
}

pub fn filterbank(ui: &mut egui::Ui, params: &[Param], values: &[f32], set: &mut Set) {
    let g = |n: &str| id_of(params, n);
    let nb = val(params, values, "Bands").round().clamp(1.0, 20.0) as usize;
    let a0 = g("Bank A Band 1");
    let b0 = g("Bank B Band 1");
    let w = ui.available_width();
    let out_w = 170.0f32.min(w * 0.3);
    ui.horizontal_top(|ui| {
        ui.vertical(|ui| {
            ui.set_width(w - out_w - 14.0);
            section(ui, "Formant Filter", |ui| {
                range_bar(ui, params, values, set, "Low Frequency", "High Frequency");
                fields(ui, params, values, &["Low Frequency", "High Frequency", "Formant Shift", "Bands"], set);
                fader_bank(ui, params, values, set, a0, nb, BLUE, "A", "a");
                ui.add_space(3.0);
                fader_bank(ui, params, values, set, b0, nb, GREEN, "B", "b");
                ui.add_space(4.0);
                set.extend(rows(ui, params, values, &[g("Fade A/B"), g("Boost A"), g("Boost B"), g("Lowest"), g("Highest"), g("Resonance"), g("Slope")], "evoc-fb-main"));
            });
        });
        ui.vertical(|ui| {
            ui.set_width(out_w);
            section(ui, "Output", |ui| {
                set.extend(rows(ui, params, values, &[g("Overdrive"), g("Level"), g("Stereo Width"), g("Stereo Mode")], "evoc-fb-out"));
            });
        });
    });
    section(ui, "Modulation", |ui| {
        ui.columns(2, |cols| {
            cols[0].label(egui::RichText::new("Shift LFO").strong().color(look::text_dim()));
            set.extend(rows(&mut cols[0], params, values, &[g("Shift LFO Intensity"), g("Shift LFO Wave")], "evoc-shift"));
            rate_field(&mut cols[0], params, values, "Shift LFO Rate", "Rate", set);
            cols[1].label(egui::RichText::new("Fade LFO").strong().color(look::text_dim()));
            set.extend(rows(&mut cols[1], params, values, &[g("Fade LFO Intensity"), g("Fade LFO Wave")], "evoc-fade"));
            rate_field(&mut cols[1], params, values, "Fade LFO Rate", "Rate", set);
        });
    });
}

// ---- TrackOscillator -------------------------------------------------------------------------

/// A key name typed into the Root field ("C", "c#", "Db", "♯", "B") as 0..11.
pub fn parse_root(text: &str) -> Option<usize> {
    let mut ch = text.trim().chars();
    let base = match ch.next()?.to_ascii_uppercase() {
        'C' => 0i32,
        'D' => 2,
        'E' => 4,
        'F' => 5,
        'G' => 7,
        'A' => 9,
        'B' => 11,
        _ => return None,
    };
    let acc = match ch.next() {
        None => 0,
        Some('#') | Some('♯') => 1,
        Some('b') | Some('♭') => -1,
        _ => return None,
    };
    Some((base + acc).rem_euclid(12) as usize)
}

/// The Root field: drag vertically to step the key, double-click to type one (C to B).
fn root_field(ui: &mut egui::Ui, r: Rect, id: egui::Id, cur: usize, names: &[&str]) -> Option<usize> {
    let edit_id = id.with("edit");
    let mut editing: Option<String> = ui.data(|d| d.get_temp(edit_id));
    ui.painter().rect_filled(r, 3.0, look::lcd_bg());
    if let Some(t) = editing.as_mut() {
        let te = ui.put(r, egui::TextEdit::singleline(t).font(look::regular(12.0)).horizontal_align(egui::Align::Center));
        crate::widgets::focus_once(ui, &te);
        let mut out = None;
        if te.lost_focus() {
            if !ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                out = parse_root(t);
            }
            ui.data_mut(|d| d.remove::<String>(edit_id));
        } else {
            ui.data_mut(|d| d.insert_temp(edit_id, t.clone()));
        }
        return out;
    }
    ui.painter().text(r.center(), Align2::CENTER_CENTER, names.get(cur).copied().unwrap_or(""), look::regular(12.0), look::text());
    let resp = ui.interact(r, id, Sense::click_and_drag());
    if resp.double_clicked() {
        ui.data_mut(|d| d.insert_temp(edit_id, names.get(cur).copied().unwrap_or("C").to_string()));
        return None;
    }
    if resp.dragged() {
        let acc_id = id.with("acc");
        let acc: f32 = ui.data(|d| d.get_temp(acc_id)).unwrap_or(0.0) - resp.drag_delta().y / 10.0;
        let steps = acc.trunc();
        ui.data_mut(|d| d.insert_temp(acc_id, acc - steps));
        if steps != 0.0 {
            return Some((cur as i32 + steps as i32).clamp(0, 11) as usize);
        }
    }
    None
}

pub fn track_oscillator(ui: &mut egui::Ui, params: &[Param], values: &[f32], set: &mut Set) {
    use lg_fx::evoc::{USER_NOTES, USER_SCALE, scale_notes};
    let g = |n: &str| id_of(params, n);
    section(ui, "Analysis In", |ui| {
        set.extend(rows(ui, params, values, &[g("Analysis In"), g("Attack"), g("Release"), g("Freeze")], "evoc-to-ana"));
        fields(ui, params, values, &["Bands"], set);
    });
    section(ui, "U/V Detection", |ui| {
        set.extend(rows(ui, params, values, &[g("U/V Sensitivity"), g("U/V Mode"), g("U/V Level")], "evoc-to-uv"));
    });
    section(ui, "Synthesis In", |ui| {
        set.extend(rows(ui, params, values, &[g("Synthesis In")], "evoc-to-syn"));
    });
    section(ui, "Tracking Oscillator", |ui| {
        set.extend(rows(ui, params, values, &[g("FM Ratio"), g("FM Int"), g("Coarse Tune"), g("Fine Tune"), g("Pitch Quantize Strength"), g("Pitch Quantize Glide"), g("Max Track")], "evoc-to-osc"));
        // Root (drag / type) and Scale (the green field opens the scale and chord menu)
        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 24.0), Sense::hover());
        let root = val(params, values, "Root").round().max(0.0) as usize % 12;
        let scale = val(params, values, "Scale").round().max(0.0) as usize;
        ui.painter().text(pos2(r.min.x + 40.0, r.center().y), Align2::RIGHT_CENTER, "Root", look::regular(12.0), look::text_dim());
        if let Some(rp) = find(params, "Root")
            && let Some(k) = root_field(ui, Rect::from_min_size(pos2(r.min.x + 52.0, r.min.y + 2.0), vec2(56.0, 20.0)), ui.scope_id().with("evoc-root"), root, rp.choices)
        {
            set.push((rp.id, k as f32));
        }
        ui.painter().text(pos2(r.min.x + 160.0, r.center().y), Align2::RIGHT_CENTER, "Scale", look::regular(12.0), look::text_dim());
        if let Some(sp) = find(params, "Scale") {
            let sr = Rect::from_min_size(pos2(r.min.x + 172.0, r.min.y + 2.0), vec2(180.0, 20.0));
            ui.painter().rect_filled(sr, 3.0, look::mix(look::lcd_bg(), GREEN, 0.25));
            if let Some(k) = crate::widgets::choice_slot(ui, sr, ui.scope_id().with("evoc-scale"), scale, sp.choices) {
                set.push((sp.id, k as f32));
            }
        }
        let id_val = |id: u32| params.iter().position(|q| q.id == id).map_or(0.0, |i| values[i]);
        let user: [bool; 12] = std::array::from_fn(|k| id_val(USER_NOTES + k as u32) >= 0.5);
        let lit = scale_notes(root, scale, &user);
        if let Some(pc) = crate::scalekb::keyboard(ui, "evoc-kb", &lit, (scale != 0 && scale != USER_SCALE).then_some(root), 54.0) {
            let new = lg_fx::pitchfx::click_note(&lit, pc);
            for (k, on) in new.iter().enumerate() {
                set.push((USER_NOTES + k as u32, *on as u8 as f32));
            }
            set.push((g("Scale"), USER_SCALE as f32));
        }
    });
    section(ui, "Formant Filter", |ui| {
        range_bar(ui, params, values, set, "Low Frequency", "High Frequency");
        fields(ui, params, values, &["Low Frequency", "High Frequency", "Formant Stretch", "Formant Shift"], set);
        set.extend(rows(ui, params, values, &[g("Lowest"), g("Highest"), g("Resonance")], "evoc-to-ff"));
    });
    section(ui, "LFO", |ui| {
        set.extend(rows(ui, params, values, &[g("LFO Shift Intensity"), g("LFO Pitch Intensity"), g("LFO Wave")], "evoc-to-lfo"));
        rate_field(ui, params, values, "LFO Rate", "Rate", set);
    });
    section(ui, "Output", |ui| {
        set.extend(rows(ui, params, values, &[g("Signal"), g("Level"), g("Stereo Width")], "evoc-to-out"));
    });
}

pub fn view(ui: &mut egui::Ui, name: &str, params: &[Param], values: &[f32], set: &mut Set) {
    if name == "EVOC 20 Filterbank" {
        filterbank(ui, params, values, set);
    } else {
        track_oscillator(ui, params, values, set);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rate_field_left_is_synced_right_is_hz() {
        assert!(t_rate(0.1) < 0.0 && t_rate(0.7) > 0.0);
        assert_eq!(t_rate(0.0), -26.0);
        assert_eq!(t_rate(RATE_SPLIT - 0.0001), -2.0);
        for r in [-11.0, -14.0, -2.0, 0.5, 5.0, 20.0] {
            let back = t_rate(rate_t(r));
            assert!((back - r).abs() < r.abs() * 0.02 + 0.01, "{r} -> {back}");
        }
        assert_eq!(rate_text(-14.0), "1/4");
        assert_eq!(rate_text(2.5), "2.50 Hz");
    }

    #[test]
    fn dragging_the_bar_moves_both_ends() {
        let (lo, hi) = move_range(100.0, 8000.0, 40.0, 400.0, 2000.0, 1000.0);
        assert!(lo > 100.0 && hi > 8000.0 && ((hi / lo) - 80.0).abs() < 0.01);
        // at the top limit the range stays
        assert_eq!(move_range(100.0, 19000.0, 100.0, 400.0, 2000.0, 1000.0), (100.0, 19000.0));
    }

    #[test]
    fn a_sweep_draws_a_level_curve() {
        let r = Rect::from_min_size(pos2(0.0, 0.0), vec2(100.0, 58.0));
        let s = bank_sweep(r, 10, pos2(5.0, 55.0), pos2(95.0, 5.0));
        assert_eq!(s.len(), 10);
        assert!(s.windows(2).all(|w| w[1].1 > w[0].1), "{s:?}");
        assert!(s[0].1 < 0.2 && s[9].1 > 0.8);
    }

    #[test]
    fn root_names_are_parsed() {
        assert_eq!(parse_root("C"), Some(0));
        assert_eq!(parse_root("c#"), Some(1));
        assert_eq!(parse_root("Db"), Some(1));
        assert_eq!(parse_root("B"), Some(11));
        assert_eq!(parse_root("H"), None);
    }
}
