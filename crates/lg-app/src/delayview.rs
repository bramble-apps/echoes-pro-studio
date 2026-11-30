//! The delay plug-ins' windows: Stereo Delay, Tape Delay and Echo. Delay Time is a knob that sets
//! milliseconds, or, with Tempo Sync / Beat Sync on, note values: a ring of clickable notes
//! (hollow), dotted values (filled dots) and triplets (squares) appears around it. Clicking a
//! note or dot also resets Deviation; choosing from the Note pop-up keeps it. Tape Delay shows
//! the current tempo in a field under its Tempo Sync button.

use egui::{Align2, Color32, Rect, Sense, Stroke, pos2, vec2};
use lg_dsp::Param;

use crate::fxviews::v;
use crate::look;

type Set = Vec<(u32, f32)>;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Kind {
    Note,
    Dot,
    Triplet,
}

/// The note values of a synced delay, longest first: for each of 1/1 … 1/64 the dotted, straight
/// and triplet value. `div` is Logic's divisor of a whole note (4 = 1/4, 6 = 1/4 triplet,
/// 5.33 = dotted 1/8).
pub fn note_list() -> Vec<(f32, Kind, String)> {
    let mut v = Vec::new();
    for d in [1.0f32, 2.0, 4.0, 8.0, 16.0, 32.0, 64.0] {
        let base = format!("1/{}", d as u32);
        v.push((d * 2.0 / 3.0, Kind::Dot, format!("{base} D")));
        v.push((d, Kind::Note, base.clone()));
        v.push((d * 1.5, Kind::Triplet, format!("{base} T")));
    }
    v
}

/// The index in `note_list` nearest to a stored divisor.
pub fn nearest(list: &[(f32, Kind, String)], div: f32) -> usize {
    (0..list.len()).min_by(|a, b| (list[*a].0 - div).abs().partial_cmp(&(list[*b].0 - div).abs()).unwrap()).unwrap_or(0)
}

/// The delay in ms of a note divisor and a deviation (percent) at a tempo.
pub fn note_ms(div: f32, deviation: f32, bpm: f32) -> f32 {
    4.0 / div.max(0.01) * 60000.0 / bpm.max(1.0) * (1.0 + deviation / 100.0)
}

/// What a ring offers: (label, kind) per position, the current one highlighted.
pub fn ring(ui: &mut egui::Ui, c: egui::Pos2, rad: f32, items: &[(Kind, String)], current: usize, id: egui::Id) -> Option<usize> {
    let p = ui.painter().clone();
    let start = std::f32::consts::PI * (0.5 + 1.0 / 6.0);
    let sweep = std::f32::consts::PI * 5.0 / 3.0;
    let n = items.len().max(2);
    let mut hit = None;
    for (k, (kind, label)) in items.iter().enumerate() {
        let a = start + sweep * k as f32 / (n - 1) as f32;
        let at = c + vec2(a.cos(), a.sin()) * rad;
        let resp = ui.interact(Rect::from_center_size(at, vec2(11.0, 11.0)), id.with(k), Sense::click()).on_hover_text(label.as_str());
        let col = if k == current { look::accent() } else if resp.hovered() { Color32::WHITE } else { look::text_dim() };
        match kind {
            Kind::Note => {
                p.circle_stroke(at, 3.2, Stroke::new(1.4, col));
                if k == current || resp.hovered() || n < 14 || k % 3 == 1 {
                    p.text(c + vec2(a.cos(), a.sin()) * (rad + 9.5), Align2::CENTER_CENTER, label, look::regular(8.0), col);
                }
            }
            Kind::Dot => {
                p.circle_filled(at, 2.2, col);
            }
            Kind::Triplet => {
                p.rect_stroke(Rect::from_center_size(at, vec2(4.0, 4.0)), 0.0, Stroke::new(1.0, col), egui::StrokeKind::Inside);
            }
        }
        if resp.clicked() {
            hit = Some(k);
        }
    }
    hit
}

/// One Delay Time block: the knob (ms, or the notes when synced) with the ring, the Note pop-up
/// and the Deviation field. `ids`: (time ms, note, deviation, :2, x2); a missing id is skipped.
#[allow(clippy::too_many_arguments)]
fn time_block(ui: &mut egui::Ui, r: Rect, salt: &str, title: &str, params: &[Param], values: &[f32], sync: bool, ids: (u32, u32, u32, Option<u32>, Option<u32>), set: &mut Set) {
    let (ms_id, note_id, dev_id, half_id, dbl_id) = ids;
    let list = note_list();
    let p = ui.painter().clone();
    p.text(pos2(r.center().x, r.min.y + 2.0), Align2::CENTER_TOP, title, look::semibold(12.0), look::text());
    let kc = pos2(r.center().x, r.min.y + 80.0);
    let sid = ui.scope_id().with(salt);
    let ms = v(params, values, ms_id);
    let div = v(params, values, note_id);
    let dev = v(params, values, dev_id);
    let cur = nearest(&list, div);
    if sync {
        let items: Vec<(Kind, String)> = list.iter().map(|x| (x.1, x.2.clone())).collect();
        if let Some(k) = ring(ui, kc, 50.0, &items, cur, sid.with("ring")) {
            // a click on a note or dot sets that value and resets Deviation
            set.push((note_id, list[k].0));
            set.push((dev_id, 0.0));
        }
    }
    let kr = Rect::from_center_size(kc, vec2(64.0, 82.0));
    if sync {
        // the knob steps through the notes (Deviation stays)
        let mut idx = cur as f32;
        let names: Vec<String> = list.iter().map(|x| x.2.clone()).collect();
        if crate::widgets::knob(ui, kr, sid.with("knob"), &mut idx, 0.0, (list.len() - 1) as f32, nearest(&list, 4.0) as f32, "Delay Time", &|x| names[(x.round().max(0.0) as usize).min(names.len() - 1)].clone()) {
            let k = (idx.round().max(0.0) as usize).min(list.len() - 1);
            if k != cur {
                set.push((note_id, list[k].0));
            }
        }
    } else {
        // free: milliseconds (a square-root taper, finer at short times)
        let mut x = (ms / 10000.0).max(0.0).sqrt();
        if crate::widgets::knob(ui, kr, sid.with("knob"), &mut x, 0.0, 1.0, (500.0f32 / 10000.0).sqrt(), "Delay Time", &|t| format!("{:.0} ms", t * t * 10000.0)) {
            set.push((ms_id, (x * x * 10000.0).clamp(0.0, 10000.0)));
        }
    }
    // the Note pop-up (Tempo Sync on) and the Deviation field
    let row_y = r.min.y + 146.0;
    let names: Vec<&str> = list.iter().map(|x| x.2.as_str()).collect();
    ui.add_enabled_ui(sync, |ui| {
        let nr = Rect::from_min_size(pos2(r.min.x + 6.0, row_y), vec2(r.width() * 0.5 - 8.0, 20.0));
        p.text(pos2(nr.min.x, nr.min.y - 1.0), Align2::LEFT_BOTTOM, "Note", look::regular(9.0), look::text_dim());
        p.rect_filled(nr, 3.0, look::lcd_bg());
        // (a pop-up choice keeps Deviation)
        if let Some(k) = crate::widgets::choice_slot(ui, nr, sid.with("note"), cur, &names) {
            set.push((note_id, list[k].0));
        }
        let dr = Rect::from_min_size(pos2(r.center().x + 2.0, row_y), vec2(r.width() * 0.5 - 8.0, 20.0));
        p.text(pos2(dr.min.x, dr.min.y - 1.0), Align2::LEFT_BOTTOM, "Deviation", look::regular(9.0), look::text_dim());
        p.rect_filled(dr, 3.0, look::lcd_bg());
        let mut d = dev;
        if crate::widgets::value_slot(ui, dr, sid.with("dev"), &mut d, -50.0, 50.0, 0.0, 0.5, &|x| format!("{x:+.1} %")) {
            set.push((dev_id, d));
        }
    });
    // :2 and x2
    if let (Some(h), Some(d)) = (half_id, dbl_id) {
        for (k, (id, label)) in [(h, ":2"), (d, "x2")].into_iter().enumerate() {
            let br = Rect::from_min_size(pos2(r.min.x + 6.0 + k as f32 * 34.0, r.min.y + 174.0), vec2(30.0, 18.0));
            if crate::fxviews::button_at(ui, br, sid.with(("half", k)), label, false).clicked() {
                set.push((id, 1.0));
            }
        }
    }
}

fn used_rest(ui: &mut egui::Ui, params: &[Param], values: &[f32], used: &[u32], salt: &str, set: &mut Set) {
    let ids: Vec<u32> = params.iter().filter(|p| !p.hidden && !used.contains(&p.id) && !p.name.starts_with('(')).map(|p| p.id).collect();
    set.extend(crate::fxviews::rows(ui, params, values, &ids, salt));
}

fn tempo_field(ui: &mut egui::Ui, r: Rect) {
    let bpm = ui.ctx().data(|d| d.get_temp::<f64>(egui::Id::new("fx-project-bpm"))).unwrap_or(120.0);
    ui.painter().rect_filled(r, 3.0, look::lcd_bg());
    ui.painter().text(r.center(), Align2::CENTER_CENTER, format!("{bpm:.2} bpm"), look::regular(12.0), look::text());
}

pub fn view(ui: &mut egui::Ui, name: &str, params: &[Param], values: &[f32], set: &mut Set) {
    let w = ui.available_width();
    match name {
        "Stereo Delay" => {
            let (area, _) = ui.allocate_exact_size(vec2(w, 200.0), Sense::hover());
            let sync = v(params, values, 10) >= 0.5;
            let half = vec2(area.width() / 2.0, area.height());
            time_block(ui, Rect::from_min_size(area.min, half), "sd-l", "Left", params, values, sync, (2, 11, 12, Some(1000), Some(1001)), set);
            time_block(ui, Rect::from_min_size(pos2(area.min.x + half.x, area.min.y), half), "sd-r", "Right", params, values, sync, (3, 13, 14, Some(1002), Some(1003)), set);
            ui.add_space(6.0);
            used_rest(ui, params, values, &[2, 3, 11, 12, 13, 14, 1000, 1001, 1002, 1003], "sd-rest", set);
        }
        "Tape Delay" => {
            let (area, _) = ui.allocate_exact_size(vec2(w, 200.0), Sense::hover());
            let sync = v(params, values, 6) >= 0.5;
            let main = Rect::from_min_size(area.min, vec2(area.width() * 0.6, area.height()));
            time_block(ui, main, "td", "Delay Time", params, values, sync, (22, 7, 8, Some(1000), Some(1001)), set);
            // Tempo Sync with the current tempo in a field below it
            let bx = pos2(main.max.x + 20.0, area.min.y + 70.0);
            let sr = Rect::from_min_size(bx, vec2(110.0, 22.0));
            if crate::fxviews::button_at(ui, sr, ui.scope_id().with("td-sync"), "Tempo Sync", sync).clicked() {
                set.push((6, if sync { 0.0 } else { 1.0 }));
            }
            tempo_field(ui, Rect::from_min_size(pos2(bx.x, bx.y + 28.0), vec2(110.0, 20.0)));
            ui.add_space(6.0);
            used_rest(ui, params, values, &[22, 7, 8, 6, 1000, 1001], "td-rest", set);
        }
        "Echo" => {
            let (area, _) = ui.allocate_exact_size(vec2(w, 170.0), Sense::hover());
            let ids: Vec<String> = ECHO_TIMES.iter().map(|s| s.to_string()).collect();
            let cur = v(params, values, 16).round().max(0.0) as usize;
            let c = pos2(area.center().x, area.min.y + 84.0);
            let items: Vec<(Kind, String)> = ids.iter().map(|s| (if s.ends_with('t') { Kind::Triplet } else if s.ends_with('.') { Kind::Dot } else { Kind::Note }, s.clone())).collect();
            if let Some(k) = ring(ui, c, 56.0, &items, cur, ui.scope_id().with("echo-ring")) {
                set.push((16, k as f32));
            }
            let mut x = cur as f32;
            let kr = Rect::from_center_size(c, vec2(66.0, 84.0));
            let top = (ids.len() - 1) as f32;
            if crate::widgets::knob(ui, kr, ui.scope_id().with("echo-knob"), &mut x, 0.0, top, 7.0, "Note", &|t| ids[(t.round().max(0.0) as usize).min(ids.len() - 1)].clone()) {
                set.push((16, x.round().clamp(0.0, top)));
            }
            ui.add_space(6.0);
            used_rest(ui, params, values, &[16], "echo-rest", set);
        }
        _ => {}
    }
}

/// Echo's Time menu, as lg-fx keeps it.
const ECHO_TIMES: &[&str] = &["1/64.", "1/32", "1/16t", "1/32.", "1/16", "1/8t", "1/16.", "1/8", "1/4t", "1/8.", "1/4", "1/2t", "1/4.", "1/2", "1/1t", "1/2.", "1/1", "2/1t", "1/1.", "2/1", "4/1t", "2/1.", "4/1"];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn note_values_match_logics_divisors() {
        let l = note_list();
        let find = |d: f32| l.iter().position(|x| (x.0 - d).abs() < 0.01).map(|i| (l[i].1, l[i].2.clone()));
        assert_eq!(find(4.0), Some((Kind::Note, "1/4".into())));
        assert_eq!(find(6.0), Some((Kind::Triplet, "1/4 T".into())));
        assert_eq!(find(16.0 / 3.0), Some((Kind::Dot, "1/8 D".into())));
        assert_eq!(nearest(&l, 5.33), nearest(&l, 16.0 / 3.0));
    }

    #[test]
    fn note_ms_at_tempo() {
        assert!((note_ms(4.0, 0.0, 120.0) - 500.0).abs() < 0.01);
        assert!((note_ms(8.0, 10.0, 120.0) - 275.0).abs() < 0.01);
    }
}
