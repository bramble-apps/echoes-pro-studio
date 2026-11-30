//! The Audio Track Editor's other regions: the track's audio regions beside the one in focus are
//! drawn in the editor's lane too, and they select as in Logic: a click selects one (it becomes
//! the edited one), Shift-click adds or removes one, a drag across the background selects every
//! region it touches. Cut / Delete with a marquee in the editor cut that segment of the region.

use crate::app::App;
use egui::{pos2, Color32, Painter, Pos2, Rect, Response, Stroke};

/// The track's other audio regions in the editor: region index and its rect (header + body).
pub fn hits(app: &App, t: usize, r: usize, top: f32, bottom: f32, x_of: &dyn Fn(f64) -> f32) -> Vec<(usize, Rect)> {
    let Some(tr) = app.project.as_ref().and_then(|p| p.tracks.get(t)) else { return Vec::new() };
    tr.regions
        .iter()
        .enumerate()
        .filter(|(k, g)| *k != r && g.audio.is_some() && g.length > 0)
        .map(|(k, g)| (k, Rect::from_min_max(pos2(x_of(g.start as f64), top), pos2(x_of((g.start + g.length) as f64), bottom))))
        .collect()
}

/// Draws the other regions (selected ones in the region colours, the rest dimmed), with their
/// names and waveforms.
pub fn draw(app: &App, p: &Painter, list: &[(usize, Rect)], t: usize, head_h: f32, body: Color32, head: Color32) {
    for &(k, rr) in list {
        if !p.clip_rect().intersects(rr) {
            continue;
        }
        let sel = app.selected_regions.contains(&(t, k));
        let Some(g) = app.project.as_ref().and_then(|pp| pp.tracks.get(t)?.regions.get(k)) else { continue };
        let hr = Rect::from_min_max(rr.min, pos2(rr.max.x, rr.min.y + head_h));
        let br = Rect::from_min_max(pos2(rr.min.x, hr.max.y), rr.max);
        let dim = |c: Color32| if sel { c } else { c.gamma_multiply(0.55) };
        let (bc, hc) = if g.muted { (Color32::from_gray(0x50), Color32::from_gray(0xa0)) } else { (dim(body), dim(head)) };
        p.rect_filled(br, 0.0, bc);
        p.rect_filled(hr, 0.0, hc);
        p.with_clip_rect(hr.intersect(p.clip_rect())).text(pos2(hr.min.x + 8.0, hr.center().y), egui::Align2::LEFT_CENTER, &g.name, crate::look::regular(12.5), Color32::from_rgb(0x1c, 0x2c, 0x44));
        let ink = if sel { Color32::from_rgb(0x1c, 0x2c, 0x44) } else { Color32::from_rgba_unmultiplied(0x1c, 0x2c, 0x44, 150) };
        crate::regiontrim::draw_wave(app, p, br, br.shrink2(egui::vec2(0.0, 1.0)), p.clip_rect(), t, k, ink);
        p.rect_stroke(rr, 0.0, Stroke::new(1.0, Color32::from_black_alpha(90)), egui::StrokeKind::Inside);
    }
}

/// What a click on `k` (Shift: `add`) does to the selection, the region in focus `r`:
/// the new selection list (the focus last).
pub fn clicked_selection(current: &[(usize, usize)], t: usize, r: usize, k: usize, add: bool) -> Vec<(usize, usize)> {
    if !add {
        return vec![(t, k)];
    }
    let mut v: Vec<(usize, usize)> = current.iter().copied().filter(|x| x.0 == t).collect();
    if !v.contains(&(t, r)) {
        v.push((t, r));
    }
    if let Some(i) = v.iter().position(|x| *x == (t, k)) {
        v.remove(i);
    } else {
        v.push((t, k));
    }
    // (the focus stays on the edited region while it's selected)
    if let Some(i) = v.iter().position(|x| *x == (t, r)) {
        let f = v.remove(i);
        v.push(f);
    }
    v
}

/// A click in the editor's lane: on another region it selects it (Shift: adds or removes it).
/// True when it was such a click.
pub fn click(app: &mut App, list: &[(usize, Rect)], t: usize, r: usize, at: Pos2, shift: bool) -> bool {
    let Some(&(k, _)) = list.iter().find(|(_, rr)| rr.contains(at)) else { return false };
    let v = clicked_selection(&app.selected_regions, t, r, k, shift);
    let focus = v.last().copied();
    app.select_regions(v);
    // (the editor keeps its zoom on the newly edited region)
    if let Some(f) = focus {
        app.audio_edit.fitted = Some(f);
    }
    true
}

/// The regions a background drag from tick `a` to `b` selects (in track order).
pub fn band_selection(app: &App, t: usize, a: f64, b: f64) -> Vec<(usize, usize)> {
    let (lo, hi) = (a.min(b), a.max(b));
    let Some(tr) = app.project.as_ref().and_then(|p| p.tracks.get(t)) else { return Vec::new() };
    tr.regions.iter().enumerate().filter(|(_, g)| g.audio.is_some() && (g.start as f64) < hi && ((g.start + g.length) as f64) > lo).map(|(k, _)| (t, k)).collect()
}

/// The background drag (Pointer tool, not on a region): a band that selects the regions it
/// crosses on release (Shift: adds them).
pub fn band(app: &mut App, ui: &egui::Ui, resp: &Response, p: &Painter, lane: Rect, on_region: &dyn Fn(Pos2) -> bool, pointer_tool: bool, t: usize, r: usize, tick_of: &dyn Fn(f32) -> f64) {
    let id = resp.id.with("ateband");
    if resp.drag_started() && pointer_tool {
        if let Some(o) = ui.input(|i| i.pointer.press_origin()).filter(|o| lane.contains(*o) && !on_region(*o)) {
            ui.data_mut(|d| d.insert_temp(id, o));
        }
    }
    let Some(o) = ui.data(|d| d.get_temp::<Pos2>(id)) else { return };
    let now = resp.interact_pointer_pos().unwrap_or(o);
    let band = Rect::from_two_pos(pos2(o.x, lane.min.y), pos2(now.x, lane.max.y));
    p.rect_filled(band, 0.0, Color32::from_white_alpha(28));
    p.rect_stroke(band, 0.0, Stroke::new(1.0, Color32::from_white_alpha(120)), egui::StrokeKind::Inside);
    if resp.drag_stopped() || !resp.dragged() {
        ui.data_mut(|d| d.remove::<Pos2>(id));
        let mut v = band_selection(app, t, tick_of(o.x), tick_of(now.x));
        if ui.input(|i| i.modifiers.shift) {
            for x in app.selected_regions.clone() {
                if x.0 == t && !v.contains(&x) {
                    v.push(x);
                }
            }
        }
        if v.is_empty() {
            return;
        }
        // (the focus stays when it's among them, else the first)
        let focus = if v.contains(&(t, r)) { (t, r) } else { v[0] };
        v.retain(|x| *x != focus);
        v.push(focus);
        app.select_regions(v);
        app.audio_edit.fitted = Some(focus);
    }
}

/// Cut / Delete with a marquee in the Audio Track Editor's Track tab: the segment of the
/// region(s) under it is cut out (Cut: to the clipboard first), as the Tracks area's marquee.
pub fn marquee_command(app: &mut App, name: &str) -> bool {
    if name != "Cut" && name != "Delete" {
        return false;
    }
    let Some((a, b)) = app.audio_edit.marquee else { return false };
    let Some((t, _)) = app.selected_region else { return false };
    let (from, to) = (a.min(b).max(0.0).round() as u32, a.max(b).max(0.0).round() as u32);
    if to <= from {
        return false;
    }
    let keep = app.ta.regions.marquee.take();
    app.ta.regions.marquee = Some(crate::regionops::Marquee { from, to, tracks: vec![t] });
    if name == "Cut" {
        crate::regionops::copy_marquee(app);
    }
    let done = crate::regionops::apply_marquee(app, crate::regionops::Cut::Delete);
    app.ta.regions.marquee = keep;
    app.audio_edit.marquee = None;
    // (the editor goes on with the region left before the cut, else the one after it)
    if let Some(tr) = app.project.as_ref().and_then(|p| p.tracks.get(t)) {
        let before = tr.regions.iter().enumerate().filter(|(_, g)| g.audio.is_some() && g.start < from).max_by_key(|(_, g)| g.start).map(|(k, _)| k);
        let after = tr.regions.iter().enumerate().filter(|(_, g)| g.audio.is_some() && g.start >= to).min_by_key(|(_, g)| g.start).map(|(k, _)| k);
        if let Some(k) = before.or(after) {
            app.select_regions(vec![(t, k)]);
            app.audio_edit.fitted = Some((t, k));
        }
    }
    done
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn click_selects_one_shift_toggles() {
        assert_eq!(clicked_selection(&[(0, 1)], 0, 1, 3, false), vec![(0, 3)]);
        // Shift adds, the edited region stays in focus (last)
        assert_eq!(clicked_selection(&[(0, 1)], 0, 1, 3, true), vec![(0, 3), (0, 1)]);
        // Shift on a selected one removes it
        assert_eq!(clicked_selection(&[(0, 3), (0, 1)], 0, 1, 3, true), vec![(0, 1)]);
        // other tracks' regions drop out
        assert_eq!(clicked_selection(&[(2, 0), (0, 1)], 0, 1, 2, true), vec![(0, 2), (0, 1)]);
    }

    fn audio(start: u32, len: u32) -> lg_core::Region {
        lg_core::Region { name: "a".into(), start, length: len, notes: Vec::new(), audio: Some(lg_core::project::AudioRef { file: "x.wav".into(), seconds: 8.0 }), muted: false, source: None, origin: None, props: Default::default(), ext: Default::default() }
    }

    #[test]
    fn marquee_delete_cuts_the_segment_and_band_selects() {
        let mut app = crate::tm::test_app();
        let p = app.project.as_mut().unwrap();
        p.tracks.truncate(0);
        let mut tr = lg_core::Track::new("A", lg_core::TrackKind::Audio);
        tr.regions = vec![audio(0, 3840), audio(4800, 960)];
        p.tracks.push(tr);
        app.after_edit();
        app.select_regions(vec![(0, 0)]);
        app.audio_edit.marquee = Some((960.0, 1920.0));
        assert!(marquee_command(&mut app, "Delete"));
        let mut spans: Vec<(u32, u32)> = app.project.as_ref().unwrap().tracks[0].regions.iter().map(|g| (g.start, g.length)).collect();
        spans.sort();
        assert_eq!(spans, vec![(0, 960), (1920, 1920), (4800, 960)]);
        assert!(app.audio_edit.marquee.is_none());
        // no marquee: not ours
        assert!(!marquee_command(&mut app, "Delete"));
        // a drag from bar 1 beat 2 to past the last region's start selects all three
        assert_eq!(band_selection(&app, 0, 480.0, 5000.0).len(), 3);
        assert_eq!(band_selection(&app, 0, 1000.0, 1100.0).len(), 0);
    }
}
