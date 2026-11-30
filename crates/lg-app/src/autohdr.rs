//! The track header with automation shown on a row tall enough for a third line, as Logic 13
//! draws it (measured, screenshots/ui-automation-shown.png, pt):
//! - line 2: after R|I, 6 pt on, a "Track" button (61 × the pills' height, the pills' grey;
//!   "Region" while the region's automation is shown; a click switches), the volume slider
//!   8.5 pt after it;
//! - line 3 (20 pt high, 30.5 pt under the pills' top): a thin disclosure chevron centred under
//!   the track icon (the automation subtracks), then from the M's left edge the mode pop-up
//!   (73 pt, white text), 6 pt, the parameter pop-up (98 pt, yellow text), 6 pt, the value
//!   (58 pt, yellow: the value at the playhead, also without automation points: "+0.0 dB");
//!   pop-ups #2C2D2D with an up-down caret.

#[allow(unused_imports)]
use crate::menuscroll::{PopupFit as _, ResponseFit as _, UiFit as _};
use crate::app::App;
use crate::automation::{self, AutoMode};
use crate::glyphs::{self, ph};
use crate::look;
use egui::{pos2, vec2, Align2, Color32, Rect, Sense};

pub const TRACK_W: f32 = 61.0;
pub const MODE_W: f32 = 73.0;
pub const PARAM_W: f32 = 98.0;
pub const VALUE_W: f32 = 58.0;
pub const GAP: f32 = 6.0;
/// The narrowest the pop-ups go before the parameter's name is cut (see line3_rects).
pub const MODE_MIN: f32 = 56.0;
pub const VALUE_MIN: f32 = 50.0;
pub const PARAM_MIN: f32 = 64.0;
pub const PARAM_FLOOR: f32 = 24.0;
/// The Track button's narrowest (its label still whole).
pub const TRACK_MIN: f32 = 46.0;
/// The volume slider's start after the Track button.
pub const SLIDER_GAP: f32 = 8.5;

fn popup_bg() -> Color32 {
    Color32::from_rgb(0x2c, 0x2d, 0x2d)
}

fn mode_green() -> Color32 {
    Color32::from_rgb(0x93, 0xfc, 0x8f)
}

fn yellow() -> Color32 {
    Color32::from_rgb(0xff, 0xee, 0x58)
}

/// Line 3's pieces: the mode from the M's left edge, the value at the line's right end (13 pt
/// in from the header's right edge), the parameter filling between them (98 pt on the measured
/// tall row, 71 pt on the narrower default one).
///
/// A narrower line (a narrow header, a nested stack member): no Logic reference, so everything
/// stays readable — the mode pop-up gives way first (to 56 pt: "Touch" and its caret), then the
/// value (to 50 pt: "+0.0 dB"), then the value goes (zero wide; the lane shows the value at its
/// left), then the parameter's name ends in "…"; they never overlap or pass the line's end.
pub fn line3_rects(line: Rect) -> (Rect, Rect, Rect) {
    line3_rects_for(line, (MODE_MIN, PARAM_MIN, VALUE_MIN))
}

/// line3_rects with the narrowest each piece may go and still show its text whole (mode,
/// parameter, value: the texts' widths plus their padding and carets, measured by line3).
pub fn line3_rects_for(line: Rect, (mode_min, param_min, value_min): (f32, f32, f32)) -> (Rect, Rect, Rect) {
    let w = line.width();
    let (mut mw, mut vw) = (MODE_W.max(mode_min), VALUE_W.max(value_min));
    let param = |mw: f32, vw: f32| w - mw - vw - 2.0 * GAP;
    if param(mw, vw) < param_min {
        mw = (mw - (param_min - param(mw, vw))).max(mode_min);
    }
    if param(mw, vw) < param_min {
        vw = (vw - (param_min - param(mw, vw))).max(value_min);
    }
    // (still too narrow: the value goes (the lane shows it at its left), the parameter keeps its
    // name; then the mode and the parameter share what there is)
    let mut gap_v = GAP;
    if param(mw, vw) < param_min {
        vw = 0.0;
        gap_v = 0.0;
    }
    let param = |mw: f32| w - mw - GAP - gap_v;
    if param(mw) < param_min {
        mw = (w - GAP - param_min).max(((w - GAP) * mode_min / (mode_min + PARAM_FLOOR)).min(mode_min)).max(0.0);
    }
    let m = Rect::from_min_size(line.min, vec2(mw.min(w), line.height()));
    let v = Rect::from_min_max(pos2(line.max.x - vw, line.min.y), line.max);
    let p = Rect::from_min_max(pos2(m.max.x + GAP, line.min.y), pos2((v.min.x - gap_v).max(m.max.x + GAP), line.max.y));
    (m, p, v)
}

/// `text` as wide as fits in `w` points in `font`: whole, or cut with "…".
pub fn fit_text(p: &egui::Painter, text: &str, font: egui::FontId, w: f32) -> String {
    let width = |s: &str| p.layout_no_wrap(s.to_string(), font.clone(), Color32::WHITE).size().x;
    if width(text) <= w {
        return text.to_string();
    }
    let chars: Vec<char> = text.chars().collect();
    for n in (0..chars.len()).rev() {
        let s: String = chars[..n].iter().collect::<String>().trim_end().to_string() + "…";
        if width(&s) <= w || n == 0 {
            return s;
        }
    }
    String::new()
}

/// The Track / Region automation button on line 2 at `x` (the pills' top `y`, height `h`),
/// ending by `max_x` (the pan knob's left, less a gap: narrower down to TRACK_MIN, else not shown).
/// Returns its rect (zero wide when not shown).
pub fn track_button(app: &mut App, ui: &mut egui::Ui, x: f32, y: f32, h: f32, t: usize, max_x: f32) -> Rect {
    let w = TRACK_W.min(max_x - x);
    if w < TRACK_MIN {
        return Rect::from_min_size(pos2(x, y), vec2(0.0, h));
    }
    let r = Rect::from_min_size(pos2(x, y), vec2(w, h));
    crate::hdrcheck::note(t, "track-button", r);
    let region = app.ax.region_view.contains(&t);
    let resp = ui.interact(r, ui.scope_id().with(("autotrackbtn", t)), Sense::click()).on_hover_text(if region { "Region automation (click: track automation)" } else { "Track automation (click: region automation)" });
    let p = ui.painter();
    p.rect_filled(r, 5.0, if resp.is_pointer_button_down_on() { look::header_pill().gamma_multiply(1.3) } else { look::header_pill() });
    p.text(r.center(), Align2::CENTER_CENTER, if region { "Region" } else { "Track" }, look::regular(12.0), Color32::WHITE);
    if resp.clicked() {
        crate::autoext::toggle_region_view(app, t);
    }
    r
}

/// The value line 3 shows: the curve's value at the playhead, else the channel's own setting
/// (volume, pan), else none.
fn value_now(app: &App, t: usize, key: automation::Key) -> Option<f32> {
    if let Some(l) = automation::lane_of(app, t, key).filter(|l| !l.points.is_empty()) {
        return lg_core::automation::value_at(l, app.position());
    }
    let tr = app.project.as_ref()?.tracks.get(t)?;
    match (key.plugin, key.param, key.rel) {
        (_, _, true) => Some(64.0),
        (None, automation::VOLUME, _) => Some(automation::db_to_logic(tr.volume_db)),
        (None, automation::PAN, _) => Some(64.0 + tr.pan * 63.0),
        _ => None,
    }
}

/// Line 3: the disclosure chevron at `chev_x`, the mode and parameter pop-ups and the value.
pub fn line3(app: &mut App, ui: &mut egui::Ui, line: Rect, chev_x: f32, t: usize) {
    let p = ui.painter().clone();
    // the chevron: the automation subtracks open or closed
    let open = app.ax.subs.get(&t).is_some_and(|s| s.open && !s.lanes.is_empty());
    let cr = Rect::from_center_size(pos2(chev_x, line.center().y), vec2(16.0, line.height()));
    let cresp = ui.interact(cr, ui.scope_id().with(("autochev", t)), Sense::click()).on_hover_text("Show / hide automation subtracks (Alt: lanes with automation)");
    glyphs::paint(&p, cr, if open { ph::CARET_DOWN } else { ph::CARET_RIGHT }, 12.0, Color32::WHITE);
    if cresp.clicked() {
        crate::autoext::disclose(app, t, ui.input(|i| i.modifiers.alt));
    }
    crate::hdrcheck::note(t, "chevron", cr);
    // (each piece no narrower than its text whole, measured: "Volume" never cut while the
    // header has room; the mode pop-up gives way first)
    let font = look::regular(12.0);
    let tw = |s: &str| p.layout_no_wrap(s.to_string(), font.clone(), Color32::WHITE).size().x;
    let key0 = automation::shown(app, t);
    let mode_label = crate::score11::auto_look(app, t).unwrap_or_else(|| automation::mode_look(app, t)).0;
    let value_text = value_now(app, t, key0).map(|v| automation::key_label(app, t, key0, v));
    let needs = (tw(&mode_label) + 7.0 + 18.0, tw(&automation::key_name(app, t, key0)) + 7.0 + 18.0, value_text.as_deref().map_or(VALUE_MIN, |v| tw(v) + 8.0));
    let (mr, pr, vr) = line3_rects_for(line, needs);
    if vr.width() > 0.0 {
        crate::hdrcheck::note(t, "value", vr);
    }
    // the mode pop-up
    let m = automation::mode(app, t);
    let (label, _, _) = crate::score11::auto_look(app, t).unwrap_or_else(|| automation::mode_look(app, t));
    let mresp = ui.interact(mr, ui.scope_id().with(("automode3", t)), Sense::click());
    p.rect_filled(mr, 5.0, popup_bg());
    // (Logic 13 measured: white "Read" on a new project's track (ui-automation-shown.png), green
    // #93FC8F on the Session Player track (ui-session-player-bass-details.png), taken here as a
    // track holding automation; grey when Off)
    let has_data = app.project.as_ref().and_then(|p| p.tracks.get(t)).is_some_and(|tr| tr.automation.iter().any(|l| !l.points.is_empty()));
    let mc = if m == AutoMode::Off { look::text_dim() } else if has_data { mode_green() } else { Color32::WHITE };
    let label = fit_text(&p, &label, look::regular(12.0), mr.width() - 7.0 - 16.0);
    let tr = p.text(pos2(mr.min.x + 7.0, mr.center().y), Align2::LEFT_CENTER, label, look::regular(12.0), mc);
    crate::hdrcheck::note(t, "mode", mr);
    crate::hdrcheck::note_text(t, "mode", tr, mr);
    glyphs::paint(&p, Rect::from_center_size(pos2(mr.max.x - 9.0, mr.center().y), vec2(12.0, 14.0)), ph::CARET_UP_DOWN, 10.0, look::text_dim());
    egui::Popup::menu(&mresp).show_fit(|ui| {
        ui.set_min_width(220.0);
        for x in AutoMode::ALL {
            if ui.add(egui::Button::selectable(x == m, x.name())).clicked() {
                crate::autoext::set_mode(app, t, x);
                ui.close();
            }
        }
        ui.separator();
        crate::autoext::mode_menu_extras(app, ui, t);
    });
    // the parameter pop-up
    let key = automation::shown(app, t);
    let muted = automation::lane_of(app, t, key).is_some_and(|l| l.muted);
    let presp = ui.interact(pr, ui.scope_id().with(("autoparam3", t)), Sense::click());
    p.rect_filled(pr, 5.0, popup_bg());
    let name = automation::key_name(app, t, key);
    let full = name.clone();
    let name = fit_text(&p, &name, look::regular(12.0), pr.width() - 7.0 - 16.0);
    if name != full {
        crate::hdrcheck::cut(t, "param");
    }
    let tr = p.text(pos2(pr.min.x + 7.0, pr.center().y), Align2::LEFT_CENTER, name, look::regular(12.0), if muted { look::text_dim() } else { yellow() });
    crate::hdrcheck::note(t, "param", pr);
    crate::hdrcheck::note_text(t, "param", tr, pr);
    glyphs::paint(&p, Rect::from_center_size(pos2(pr.max.x - 9.0, pr.center().y), vec2(12.0, 14.0)), ph::CARET_UP_DOWN, 10.0, look::text_dim());
    egui::Popup::menu(&presp).show_fit(|ui| automation::param_menu(app, ui, t, key, &mut |app, k| automation::show_key(app, t, k)));
    // the value (with points: drag to trim the curve, autoext.rs)
    if vr.width() > 0.0 {
        let has_points = automation::lane_of(app, t, key).is_some_and(|l| !l.points.is_empty());
        if has_points {
            crate::autoext::trim_field(app, ui, vr, t, true);
        } else {
            p.rect_filled(vr, 5.0, popup_bg());
            if let Some(v) = value_now(app, t, key) {
                let text = fit_text(&p, &automation::key_label(app, t, key, v), look::regular(12.0), vr.width() - 6.0);
                let tr = p.text(vr.center(), Align2::CENTER_CENTER, text, look::regular(12.0), yellow());
                crate::hdrcheck::note_text(t, "value", tr, vr);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn line_three_as_measured() {
        // the M's left edge at 831 pt in the measured shot: 831-904, 910-1008, 1014-1072
        let (m, p, v) = line3_rects(Rect::from_min_size(pos2(831.0, 291.0), vec2(241.0, 20.0)));
        assert_eq!((m.min.x, m.max.x), (831.0, 904.0));
        assert_eq!((p.min.x, p.max.x), (910.0, 1008.0));
        assert_eq!((v.min.x, v.max.x), (1014.0, 1072.0));
        // the default-height row's shot: 858-931, 937-1008, 1014-1072
        let (m, p, v) = line3_rects(Rect::from_min_max(pos2(858.0, 203.0), pos2(1072.0, 223.0)));
        assert_eq!((m.max.x, p.min.x, p.max.x, v.min.x), (931.0, 937.0, 1008.0, 1014.0));
    }

    #[test]
    fn narrow_lines_stay_readable() {
        // the user's E22 at the narrowest header (265 pt), a nested stack member: 154 pt
        let line = Rect::from_min_size(pos2(0.0, 0.0), vec2(154.0, 20.0));
        let (m, p, v) = line3_rects(line);
        assert_eq!(v.width(), 0.0);
        assert!(p.width() >= PARAM_MIN && m.width() >= MODE_MIN && m.max.x + GAP <= p.min.x + 0.01 && p.max.x <= line.max.x);
        // a bit wider: all three, none under its minimum, no overlap
        let line = Rect::from_min_size(pos2(0.0, 0.0), vec2(190.0, 20.0));
        let (m, p, v) = line3_rects(line);
        assert!(m.width() >= MODE_MIN && p.width() >= PARAM_MIN && v.width() >= VALUE_MIN);
        assert!(m.max.x < p.min.x && p.max.x < v.min.x && v.max.x <= line.max.x);
        // very narrow: never past the line
        let (m, p, _) = line3_rects(Rect::from_min_size(pos2(0.0, 0.0), vec2(60.0, 20.0)));
        assert!(m.max.x <= p.min.x && p.max.x <= 60.01);
    }

    #[test]
    fn volume_whole_when_the_header_has_room() {
        // the user's 304 pt header, a stack's main track: 189 pt of line; "Volume" needs about 69
        let (m, p, v) = line3_rects_for(Rect::from_min_size(pos2(0.0, 0.0), vec2(189.0, 20.0)), (52.0, 69.0, 50.0));
        assert!(p.width() >= 69.0 && m.width() >= 52.0 && v.width() >= 50.0, "{m:?} {p:?} {v:?}");
        assert!(m.max.x <= p.min.x && p.max.x <= v.min.x && v.max.x <= 189.0);
        // 150 pt: the value goes, mode and Volume whole
        let (m, p, v) = line3_rects_for(Rect::from_min_size(pos2(0.0, 0.0), vec2(150.0, 20.0)), (52.0, 69.0, 50.0));
        assert!(v.width() == 0.0 && p.width() >= 69.0 && m.width() >= 52.0);
    }

    #[test]
    fn value_without_points_is_the_channel_setting() {
        let mut app = crate::tm::test_app();
        app.project.as_mut().unwrap().tracks[0].volume_db = 0.0;
        let k = automation::Key::channel(automation::VOLUME);
        let v = value_now(&app, 0, k).unwrap();
        assert_eq!(automation::key_label(&app, 0, k, v), "+0.0 dB");
    }
}
