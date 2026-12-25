//! The tracks area (Logic Pro 13): a local menu bar (Edit, Functions, View), the track list
//! with headers (number, icon, name, Mute / Solo, volume) and, beside it, the ruler (bars, the
//! cycle area, the playhead) over the lanes where regions sit. Regions show their notes (MIDI)
//! or waveform (audio) in their track's colour.
//!
//! Interactions (as Logic): click a region to select it (and its track), drag to move it (it
//! snaps to beats; Shift: no snapping), double-click it to open the Piano Roll; click or drag in
//! the ruler to move the playhead, drag in its top half to set the cycle; the wheel scrolls the
//! tracks, Shift + wheel (or a sideways swipe) scrolls the time, ⌘ + wheel or a pinch zooms.

#[allow(unused_imports)]
use crate::menuscroll::{PopupFit as _, ResponseFit as _, UiFit as _};
use egui::{pos2, vec2, Align2, Color32, CursorIcon, Rect, Sense, Stroke};
use lg_core::TrackKind;

use crate::app::{App, Drag};
use crate::edit::Tool;
use crate::look;

/// The track headers' width: Logic's minimum 265 pt, up to 547 (RESIZING.txt).
pub const HEADER_W: f32 = 265.0;
/// The headers' width in a new window: Logic's 325 pt (win-tracks-1-instrument-track.png).
pub const HEADER_W_DEFAULT: f32 = 325.0;
const GLOBAL_ROW: f32 = 28.0;
/// Logic 13's global tracks (G) and their heights: the Tempo lane is tall, with its scale.
/// The arrangement markers the (+) adds, in Logic's order.
pub const SECTIONS: [&str; 8] = ["Intro", "Verse", "Chorus", "Verse", "Chorus", "Bridge", "Chorus", "Outro"];
/// A track's default height: Logic's 64 pt rows (the last point is the line under the row).
pub const ROW_H: f32 = 64.0;
/// The Transposition global track's height.
const TRANSPOSITION_H: f32 = 44.0;
/// The local menu bar (Edit, Functions, View) and the ruler: Logic's 42 pt bar, a ruler of two
/// 20 pt strips and the 1 pt seam under it.
const LOCAL_H: f32 = 42.0;
const RULER_H: f32 = 41.0;
/// The room before bar 1 in the lanes and the ruler.
const LANE_INSET: f32 = 8.0;

pub fn show(app: &mut App, ui: &mut egui::Ui, area: Rect) {
    crate::tracksel::frame(app);
    crate::trackarea::sync(app);
    let tv = crate::tracksview::apply(&app.logic_settings);
    let p = ui.painter_at(area);
    p.rect_filled(area, 0.0, look::ta_lane());
    // ---- the local menu bar
    let local = Rect::from_min_size(area.min, vec2(area.width(), LOCAL_H));
    p.rect_filled(local, 0.0, look::header_bg());
    p.hline(local.x_range(), local.max.y - 0.5, Stroke::new(1.0, look::ta_seam()));
    // (laid out by its width: Logic's full set when it fits, the rest in "…"; barfit.rs)
    crate::barfit::tracks_bar(app, ui, local);
    // ---- the list header and the ruler
    let hw = app.header_w.clamp(HEADER_W, 547.0);
    let head = Rect::from_min_size(pos2(area.min.x, local.max.y), vec2(hw, RULER_H));
    let grid_w = crate::liveloops::grid_width(app, area.width() - hw);
    let ruler = Rect::from_min_max(pos2(head.max.x + grid_w, local.max.y), pos2(area.max.x, local.max.y + RULER_H));
    p.rect_filled(head, 0.0, look::ta_header());
    p.rect_filled(ruler, 0.0, look::ta_ruler());
    // the seam under the ruler and the header row (Logic's black 1 pt line)
    p.hline(head.min.x..=ruler.max.x, ruler.max.y - 0.5, Stroke::new(1.0, look::ta_seam()));
    // Logic's row over the headers (Logic 13 screenshots): + (New Tracks) and Duplicate Track,
    // 33 × 24 pt buttons 43 pt apart from 10 pt in; at the right, 10 pt in from the divider, the
    // Global Tracks button (an arrow in a rounded box: down while they're hidden, up while shown)
    let tips = ["New Tracks (Ctrl+Alt+N)", "New Track with Duplicate Settings (Ctrl+D)"];
    for (i, tip) in tips.into_iter().enumerate() {
        let r = crate::trackhdr::row_slot(head, i);
        let resp = ui.interact(r, ui.scope_id().with(("hbtn", i)), Sense::click()).on_hover_text(tip);
        p.rect_filled(r, 6.0, if resp.hovered() { look::button_on() } else { look::header_pill() });
        let col = look::text();
        crate::glyphs::paint(&p, r, if i == 0 { crate::glyphs::ph::PLUS } else { crate::glyphs::tb::COPY_PLUS }, 17.0, col);
        if i == 1 {
            crate::trackhdr::duplicate_button(app, ui, &resp);
        }
        if resp.clicked() && i == 0 {
            crate::trackhdr::add_clicked(app, ui);
        }
    }
    {
        let r = crate::trackhdr::global_slot(head);
        let resp = ui.interact(r, ui.scope_id().with(("hbtn", 2)), Sense::click()).on_hover_text("Show/Hide Global Tracks (G)");
        p.rect_filled(r, 6.0, if resp.hovered() { look::button_on() } else { look::header_pill() });
        let icon = if app.global_tracks { crate::glyphs::tb::SQUARE_ARROW_UP } else { crate::glyphs::tb::SQUARE_ARROW_DOWN };
        crate::glyphs::paint(&p, r, icon, 17.0, look::text());
        if resp.clicked() {
            app.global_tracks = !app.global_tracks;
        }
    }
    // (Clear/Recall Solo and the Hide button, once they are in use)
    crate::trackhdr::top_row(app, ui, head);
    // the global tracks (G): Marker, Tempo, Signature, between the ruler and the tracks
    let global_h = if app.global_tracks { crate::globals::total_h(app, TRANSPOSITION_H) } else { 0.0 };
    // (View ▸ Secondary Ruler: a strip under the ruler in the other time format, tview.rs)
    let sec_h = if crate::tview::secondary_ruler() { crate::tview::SECONDARY_H } else { 0.0 };
    let sec = Rect::from_min_max(pos2(ruler.min.x, ruler.max.y), pos2(ruler.max.x, ruler.max.y + sec_h));
    let global = Rect::from_min_max(pos2(area.min.x, sec.max.y), pos2(area.max.x, sec.max.y + global_h));
    // (Logic leaves 8 pt before bar 1: the lanes' time origin is that far in from the divider;
    // the strip shows the rows' backgrounds and the playhead's head at bar 1 in full)
    let lanes = Rect::from_min_max(pos2(ruler.min.x + LANE_INSET, global.max.y), area.max);
    let lanes_bg = Rect::from_min_max(pos2(ruler.min.x, global.max.y), area.max);
    crate::barfit::auto_zoom(app, lanes.height(), lanes.width());
    let headers = Rect::from_min_max(pos2(area.min.x, global.max.y), pos2(head.max.x, area.max.y));
    crate::browser::note_lanes(app, Rect::from_min_max(pos2(area.min.x, lanes.min.y), lanes.max));
    crate::dropzones::note_headers(Rect::from_min_max(pos2(headers.min.x, lanes.min.y), pos2(lanes.min.x, lanes.max.y)));
    crate::chordid::chord_lane(None);
    if app.global_tracks {
        global_tracks(app, ui, global, lanes.min.x);
    }
    let bar_t = app.bar_ticks() as f32;
    let bw0 = app.bar_w;
    let x_of0 = move |tick: f32, scroll: f32| lanes.min.x + (tick / bar_t - scroll) * bw0;
    let _ = x_of0;
    // (Show/Hide Automation changed the rows' heights: the same track stays at the top)
    crate::trackarea::follow_auto_toggle(app);
    // ---- scrolling and zoom (over the tracks)
    let hover = ui.input(|i| i.pointer.hover_pos()).is_some_and(|h| Rect::from_min_max(head.min, area.max).contains(h)) && !kn_ui::pointer_over_window(ui.ctx());
    if hover {
        let (scroll, zoom, cmd, shift, alt) = ui.input(|i| (i.smooth_scroll_delta, i.zoom_delta(), i.modifiers.command, i.modifiers.shift, i.modifiers.alt));
        if alt && !cmd && scroll.y != 0.0 {
            // Option-scroll: every track's height zooms proportionally
            app.ta.v_zoom = v_zoom_scrolled(app.ta.v_zoom, scroll.y);
        } else if cmd && scroll.y != 0.0 {
            zoom_at(app, 1.0 + scroll.y * 0.003, ui.input(|i| i.pointer.hover_pos()).map_or(lanes.min.x, |h| h.x), lanes.min.x);
            if app.playing() {
                app.catch_off = true;
            }
        } else if (zoom - 1.0).abs() > 0.001 {
            zoom_at(app, zoom, ui.input(|i| i.pointer.hover_pos()).map_or(lanes.min.x, |h| h.x), lanes.min.x);
        } else {
            let (dx, dy) = if shift { (scroll.y, 0.0) } else { (scroll.x, scroll.y) };
            // (over the Live Loops grid a sideways scroll moves its scenes, liveloops.rs show_grid,
            // not the Tracks area's bars; up and down stay shared, the rows being the same tracks)
            let over_grid = grid_w > 0.0 && ui.input(|i| i.pointer.hover_pos()).is_some_and(|h| h.x >= head.max.x && h.x < head.max.x + grid_w);
            let dx = if over_grid { 0.0 } else { dx };
            // (scrolling stops a little after the Project End marker, as Logic's)
            app.scroll_x = (app.scroll_x - dx / app.bar_w).min(crate::projend::max_scroll(app, lanes.width()).max(app.scroll_x)).max(crate::projend::min_scroll(app));
            // scrolling by hand while playing turns Catch off until playback stops or ` is
            // pressed, as Logic does (otherwise the view jumps back to the playhead)
            if dx != 0.0 && app.playing() {
                app.catch_off = true;
            }
            let total = crate::trackarea::total_h(&crate::trackarea::rows(app));
            app.scroll_y = (app.scroll_y - dy).clamp(0.0, (total - lanes.height() + 40.0).max(0.0));
            crate::scrollnum::scrolled(app, lanes, dx, dy);
        }
    }
    let scroll = app.scroll_x;
    let bw = app.bar_w;
    let px_per_tick = bw / bar_t;
    let x_of = move |tick: f32, scroll: f32| lanes.min.x + (tick / bar_t - scroll) * bw;
    // ---- ruler: bars, the cycle area, the playhead. Logic's ruler is two 20 pt strips: the
    // upper one the bar numbers and the cycle band, the lower one the ticks (bars full height,
    // beats 8 pt) and the playhead's head
    let rp = ui.painter_at(ruler);
    let first = scroll.floor() as i32;
    let visible = (ruler.width() / app.bar_w).ceil() as i32 + 1;
    let step = if app.bar_w < 18.0 { 8 } else if app.bar_w < 34.0 { 4 } else if app.bar_w < 60.0 { 2 } else { 1 };
    let upper_r = Rect::from_min_max(ruler.min, pos2(ruler.max.x, ruler.min.y + 20.0));
    let lower_r = Rect::from_min_max(pos2(ruler.min.x, upper_r.max.y), pos2(ruler.max.x, ruler.max.y - 1.0));
    let (ca, cb) = app.cycle;
    let cycle_on = app.cycle_on();
    // the cycle area: the upper strip's band (grey while Cycle is off, yellow while on)
    let crect = Rect::from_min_max(pos2(x_of(ca as f32, scroll), upper_r.min.y), pos2(x_of(cb as f32, scroll), upper_r.max.y));
    if cb > ca {
        rp.rect_filled(crect, 0.0, if cycle_on { look::cycle() } else { look::ta_cycle_off() });
        crate::settings8::skip_stripes(app, &rp, crect);
    }
    rp.hline(lower_r.x_range(), lower_r.min.y + 0.5, Stroke::new(1.0, Color32::from_black_alpha(110)));
    // (the Project Start and End triangles: projend.rs, after the bars)
    let beats = app.project.as_ref().map_or(4, |p| p.signature.0.max(1)) as f32;
    let num_col = |x: f32| if cycle_on && x > crect.min.x && x < crect.max.x { Color32::from_gray(0x20) } else { Color32::from_gray(0xf7) };
    // (the Project End marker sits right of its bar line: that bar's number moves past it)
    let end_x = x_of(crate::projend::end(app) as f32, scroll);
    // (Use musical grid off: the ruler reads in time, timeruler.rs; the bars keep their ticks)
    let musical = app.rec.musical_grid;
    let bar_mark = |rp: &egui::Painter, x: f32, n: i32, numbered: bool| {
        if numbered && musical {
            rp.vline(x, upper_r.min.y + 2.0..=upper_r.max.y, Stroke::new(1.0, look::ta_ruler_bar()));
            let nx = if (x - end_x).abs() < 0.5 { x + 11.0 } else { x + 4.0 };
            rp.text(pos2(nx, upper_r.min.y - 0.5), Align2::LEFT_TOP, format!("{n}"), look::regular(13.0), num_col(x + 4.0));
        }
        rp.vline(x, lower_r.min.y..=lower_r.max.y, Stroke::new(1.0, look::ta_ruler_tick()));
    };
    // (the beats between the bars, where there is room)
    let beat_w = app.bar_w / beats;
    // (signature changes: the bars from the signature map)
    let sig_bars = crate::arranging::bar_lines(app, (first.max(0) as f32 * bar_t) as u32, ((first + visible).max(0) as f32 * bar_t) as u32);
    if let Some(bars) = &sig_bars {
        for &(t, n) in bars {
            bar_mark(&rp, x_of(t as f32, scroll), n as i32, (n as i32 - 1) % step == 0);
        }
    }
    for b in first..first + visible {
        // (with signature changes the map draws from bar 1; bars before it, from a Project Start
        // moved earlier, count back in the first signature)
        if sig_bars.is_some() && b >= 0 {
            break;
        }
        let x = x_of(b as f32 * bar_t, scroll);
        bar_mark(&rp, x, b + 1, b.rem_euclid(step) == 0);
        if beat_w >= 6.0 {
            for k in 1..beats as i32 {
                rp.vline(x + k as f32 * beat_w, lower_r.max.y - 8.0..=lower_r.max.y, Stroke::new(1.0, look::ta_ruler_tick()));
            }
        }
        // (zoomed in: beat and division numbers and division ticks, rulerunits.rs)
        if musical {
            let den = app.project.as_ref().map_or(4, |p| p.signature.1);
            crate::rulerunits::bar(&rp, x, b + 1, beat_w, beats as i32, crate::rulerunits::divs_per_beat(den), upper_r, lower_r, &num_col);
        }
    }
    if sec_h > 0.0 {
        p.rect_filled(Rect::from_min_max(pos2(area.min.x, sec.min.y), pos2(head.max.x, sec.max.y)), 0.0, look::ta_header());
        crate::tview::secondary(app, &ui.painter_at(sec), sec, &|t: f32| x_of(t, scroll), scroll * bar_t, (scroll + ruler.width() / bw) * bar_t, px_per_tick, musical);
    }
    if !musical {
        let (t0, t1) = ((scroll * bar_t) as f64, ((scroll + ruler.width() / bw) * bar_t) as f64);
        for (t, text) in crate::timeruler::labels(app, t0, t1, px_per_tick as f64) {
            let x = x_of(t as f32, scroll);
            rp.vline(x, upper_r.min.y + 2.0..=upper_r.max.y, Stroke::new(1.0, look::ta_ruler_bar()));
            rp.text(pos2(x + 4.0, upper_r.min.y - 0.5), Align2::LEFT_TOP, text, look::regular(13.0), num_col(x + 4.0));
        }
    }
    // the ruler (Logic, DRAGS.txt): the upper strip (bar numbers) draws a cycle area and turns
    // Cycle on (dragging inside the area moves it; a click toggles Cycle); the lower strip
    // moves the playhead
    let r_resp = ui.interact(ruler, ui.scope_id().with("ruler"), Sense::click_and_drag());
    crate::menus::context_menu(app, &r_resp, "ruler");
    // (the Chord track hidden: its chords in the ruler; Command-drag moves one, b28c.rs)
    crate::b28c::ruler_chords(app, ui, lower_r, &|t: f32| x_of(t, scroll), &|x: f32| ((x - lanes.min.x) / bw + scroll) * bar_t, px_per_tick);
    let sig = app.project.as_ref().map_or((4, 4), |p| p.signature);
    if let Some(pp) = r_resp.interact_pointer_pos() {
        let tick = ((pp.x - lanes.min.x) / bw + scroll) * bar_t;
        let beat = bar_t / sig.0.max(1) as f32;
        let snap = |t: f32| ((t / beat).round() * beat).max(0.0);
        let upper = |y: f32| y < ruler.min.y + RULER_H / 2.0;
        if r_resp.drag_started() {
            let from = r_resp.interact_pointer_pos().map_or(pp, |_| ui.input(|i| i.pointer.press_origin()).unwrap_or(pp));
            let from_tick = ((from.x - lanes.min.x) / bw + scroll) * bar_t;
            app.drag = if upper(from.y) { Some(Drag::Cycle { from_tick, start: app.cycle }) } else { Some(Drag::Playhead) };
            // (Option in the lower strip: drag the playhead's top down to zoom in, up out; rulerzoom.rs)
            if !upper(from.y) && ui.input(|i| i.modifiers.alt && !i.modifiers.command) {
                app.drag = None;
                crate::rulerzoom::start(app, ui.ctx(), from.y, from.x - lanes.min.x);
            }
            // (the middle moves it, an edge moves that locator, outside draws a new one: cycledrag.rs)
            crate::cycledrag::remember(ui.ctx(), upper(from.y).then(|| crate::cycledrag::grab_at(from.x, crect.min.x, crect.max.x, cb > ca)));
        }
        // a cycle dragged down (to drop it on the Marker track) keeps its place; Shift lets it
        // move sideways too
        let origin = ui.input(|i| i.pointer.press_origin()).unwrap_or(pp);
        let down_drag = pp.y > ruler.max.y && (pp.y - origin.y).abs() > (pp.x - origin.x).abs() && !ui.input(|i| i.modifiers.shift);
        if r_resp.dragged() && crate::rulerzoom::active(ui.ctx()) {
            crate::rulerzoom::drag(app, ui.ctx(), pp.y);
        }
        match app.drag {
            Some(Drag::Cycle { start, .. }) if r_resp.dragged() && down_drag => {
                app.set_cycle(start);
            }
            Some(Drag::Cycle { from_tick, start }) if r_resp.dragged() => {
                let grab = crate::cycledrag::current(ui.ctx()).unwrap_or(crate::cycledrag::Grab::New);
                let csnap = crate::cycledrag::snapper(app, ui.input(|i| i.modifiers), px_per_tick);
                let c = crate::cycledrag::dragged(grab, start, from_tick, tick, &*csnap);
                if let Some(cur) = crate::cycledrag::cursor(grab) {
                    ui.ctx().set_cursor_icon(if cur == egui::CursorIcon::Grab { egui::CursorIcon::Grabbing } else { cur });
                }
                if c.1 > c.0 {
                    app.set_cycle(c);
                    if !app.cycle_on() {
                        app.toggle_cycle();
                    }
                    app.help_tag = Some(vec![
                        ("Cycle Range".into(), String::new()),
                        ("Left:".into(), crate::app::bbdt(c.0, sig)),
                        ("Length:".into(), crate::app::bbdt_len(c.1 - c.0, sig)),
                        ("Right:".into(), crate::app::bbdt(c.1, sig)),
                    ]);
                }
            }
            Some(Drag::Playhead) if r_resp.dragged() => {
                // (paused: the drag scrubs, scrub.rs)
                let before = app.position();
                app.locate(snap(tick) as f64);
                let dt = ui.input(|i| i.stable_dt);
                crate::scrub::moved(app, before, app.position(), dt);
            }
            _ => {
                if r_resp.clicked() {
                    if ui.input(|i| i.modifiers.alt && i.modifiers.command) {
                        // Option-Command-click: shows or hides the autopunch area
                        app.edit_command(&ui.ctx().clone(), "Toggle Autopunch Mode");
                    } else if upper(pp.y) && ui.input(|i| i.modifiers.shift) && cb > ca {
                        // Shift-click: the nearer cycle border to the click (Shift-Option: the
                        // other one), as the left or right Trim tool
                        let t = snap(tick) as u32;
                        let left = crate::scorelevel::cycle_trim_left(t, (ca, cb), ui.input(|i| i.modifiers.alt));
                        app.set_cycle(if left { (t.min(cb.saturating_sub(1)), cb) } else { (ca, t.max(ca + 1)) });
                    } else if upper(pp.y) && tick >= ca as f32 && tick <= cb as f32 && ui.input(|i| i.modifiers.command) {
                        // Command-click: Skip Cycle (playback jumps over the range)
                        crate::settings8::toggle_skip_cycle(app);
                    } else if upper(pp.y) && tick >= ca as f32 && tick <= cb as f32 {
                        app.toggle_cycle();
                    } else if !upper(pp.y) {
                        app.locate(snap(tick) as f64);
                        // Shift-click: the cycle over the marker at the click, if there is one
                        if ui.input(|i| i.modifiers.shift) {
                            crate::settings8::cycle_to_marker_at(app, tick.max(0.0) as u32);
                        }
                    }
                }
            }
        }
    }
    // (Shift over the cycle strip: the left or right Trim tool pointer, Shift-Option the other)
    if let Some(hp) = r_resp.hover_pos().filter(|hp| hp.y < ruler.min.y + RULER_H / 2.0 && ui.input(|i| i.modifiers.shift) && cb > ca) {
        let t = (((hp.x - lanes.min.x) / bw + scroll) * bar_t).max(0.0) as u32;
        let left = crate::scorelevel::cycle_trim_left(t, (ca, cb), ui.input(|i| i.modifiers.alt));
        ui.ctx().set_cursor_icon(if left { egui::CursorIcon::ResizeWest } else { egui::CursorIcon::ResizeEast });
    } else if let Some(hp) = r_resp.hover_pos().filter(|hp| hp.y < ruler.min.y + RULER_H / 2.0 && app.drag.is_none()) {
        // (the locators: the resize pointer; the middle: the hand)
        if let Some(cur) = crate::cycledrag::cursor(crate::cycledrag::grab_at(hp.x, crect.min.x, crect.max.x, cb > ca)) {
            ui.ctx().set_cursor_icon(cur);
        }
    }
    if r_resp.drag_stopped() {
        crate::cycledrag::remember(ui.ctx(), None);
        crate::rulerzoom::stop(ui.ctx());
        if let (Some(Drag::Cycle { start, .. }), Some(pp)) = (app.drag.clone(), ui.input(|i| i.pointer.interact_pos())) {
            // (into the autopunch strip: the autopunch area takes the cycle's range, arrange10.rs)
            if !crate::arrange10::cycle_dropped(app, pp, ruler, start) {
                crate::markers::cycle_dropped(app, pp, ((pp.x - lanes.min.x) / bw + scroll) * bar_t);
            }
            // (Command-drag: the regions split at the new locators, arrange10.rs)
            if ui.input(|i| i.modifiers.command) {
                crate::arrange10::split_by_cycle(app, &ui.ctx().clone());
            }
        }
        app.drag = None;
    }
    {
        let xo = |t: f32| x_of(t, scroll);
        let to = |x: f32| ((x - lanes.min.x) / bw + scroll) * bar_t;
        let shown = !(app.global_tracks && crate::globals::rows(app).iter().any(|r| r.0 == crate::globals::MARKER));
        crate::markers::ruler(app, ui, ruler, &xo, &to, shown);
        // the Project End marker (projend.rs)
        crate::projend::ruler(app, ui, upper_r, &xo, &to);
    }
    // Autopunch's punch locators (the red strip)
    crate::recording::ruler(app, ui, ruler, lanes.min.x, scroll * bar_t, px_per_tick);
    // the marquee ruler (View ▸ Marquee Ruler): a strip along the ruler's bottom
    crate::regionparams::marquee_ruler(app, ui, ruler, lanes.min.x, scroll * bar_t, px_per_tick);
    // ---- rows: headers and lanes
    if app.project.is_none() {
        return;
    }
    let rows = crate::trackarea::rows(app);
    let rows_h = crate::trackarea::total_h(&rows);
    // (Delete / Backspace: App::keys sends Edit ▸ Delete to the area with key focus, focus.rs)
    let hp = ui.painter_at(headers);
    let lp = ui.painter_at(lanes);
    let bgp = ui.painter_at(lanes_bg);
    hp.rect_filled(headers, 0.0, look::ta_header());
    let mut region_pressed = None;
    // (registered first, so regions on top of it take their own clicks)
    // (drags too: the rubber band and the Zoom tool's rectangle, lanedrag.rs)
    let empty = ui.interact(lanes, ui.scope_id().with("lanes-bg"), Sense::click_and_drag());
    // (kept each frame: the Pencil's region goes where the button went down)
    let empty_press = crate::rolltools::press_pos(ui, &empty);
    let below_tracks = empty.interact_pointer_pos().or(ui.ctx().pointer_hover_pos()).is_some_and(|pp| pp.y > headers.min.y + rows_h - app.scroll_y);
    crate::menus::context_menu(app, &empty, if below_tracks { "tracks-empty-below" } else { "tracks-area-empty-lane" });
    // a header being dragged: where it would land (the others slide to make room; the lanes
    // follow on release, as Logic's)
    let reorder = app.ta.reorder.and_then(|(t, y0)| {
        let from = rows.iter().position(|r| r.t == t)?;
        let py = ui.input(|i| i.pointer.hover_pos())?.y;
        let rel = py - headers.min.y + app.scroll_y;
        let to = rows.iter().position(|r| rel < r.y + r.h / 2.0).unwrap_or(rows.len());
        Some((from, to, py - y0))
    });
    // (the bar lines: drawn on each track's lane only, as Logic's)
    let bar_xs: Vec<f32> = match &sig_bars {
        Some(bars) => bars.iter().map(|b| x_of(b.0 as f32, scroll)).collect(),
        None => (first..first + visible).map(|b| x_of(b as f32 * bar_t, scroll)).collect(),
    };
    // (the rows' widgets are clipped below the "+ / duplicate / S" row and the ruler, as the
    // lanes are: a track scrolled half out of view doesn't draw over them)
    let rows_clip_saved = ui.clip_rect();
    ui.set_clip_rect(rows_clip_saved.intersect(Rect::from_min_max(pos2(area.min.x, headers.min.y), area.max)));
    crate::hdrcheck::begin();
    let mut any_solo = app.project.as_ref().is_some_and(|p| p.tracks.iter().any(|x| x.solo));
    for (vis, row_info) in rows.iter().enumerate() {
        let i = row_info.t;
        let Some((t_kind, dim, has_stack, has_alts, t_pan, t_vol, t_mute, t_solo, t_off)) = app
            .project
            .as_ref()
            .and_then(|p| p.tracks.get(i))
            .map(|t| {
                (
                    t.kind,
                    t.extra.hidden,
                    t.extra.stack.is_some(),
                    !t.extra.alternatives.is_empty(),
                    t.pan,
                    t.volume_db,
                    t.mute,
                    t.solo,
                    t.extra.set.off,
                )
            })
        else {
            continue;
        };
        // (the automation subtracks below the track's own row: autoext.rs)
        let asub = crate::autoext::sub_h(app, i);
        // (and the inactive track alternatives' rows under those: altrows.rs)
        // (and an opened take folder's lanes: takes.rs)
        let sub = asub + crate::altrows::h(app, i) + crate::takes::open_h(app, i);
        let rh = row_info.h - sub;
        let y = headers.min.y + row_info.y - app.scroll_y;
        if y + rh < headers.min.y || y > headers.max.y {
            continue;
        }
        // (while a header is dragged: its row floats with the pointer, the others slide)
        let slide = match reorder {
            Some((from, to, _)) if vis != from && to > from && vis > from && vis < to => -rows[from].h,
            Some((from, to, _)) if vis != from && to < from && vis >= to && vis < from => rows[from].h,
            Some((from, _, dy)) if vis == from => dy,
            _ => 0.0,
        };
        let row = Rect::from_min_size(pos2(headers.min.x, y + slide), vec2(hw, rh));
        crate::hdrcheck::row(i, row);
        let lane = Rect::from_min_max(pos2(lanes.min.x, y), pos2(lanes.max.x, y + rh));
        let lane_bg = Rect::from_min_max(pos2(lanes_bg.min.x, y), lane.max);
        let selected = app.selected_track == Some(i) || app.ta.selected.contains(&i);
        // (Logic: plain rows on the column's grey, the selected one lighter; a hairline under
        // each header, a darker line under each lane; no alternating lanes)
        if selected {
            hp.rect_filled(row, 0.0, look::ta_header_selected());
            bgp.rect_filled(lane_bg, 0.0, look::ta_lane_selected());
        }
        if reorder.is_some_and(|r| r.0 == vis) {
            hp.rect_filled(row, 0.0, look::ta_header_selected().gamma_multiply(1.3));
        }
        hp.hline(row.x_range(), row.max.y - 0.5, Stroke::new(1.0, look::ta_header_sep()));
        bgp.hline(lane_bg.x_range(), lane.max.y - 0.5, Stroke::new(1.0, look::ta_lane_line()));
        // the bar lines over the lane (View ▸ Grid Lines)
        for &x in bar_xs.iter().filter(|_| crate::tview::grid_lines()) {
            bgp.vline(x, lane.min.y..=lane.max.y - 1.0, Stroke::new(1.0, look::ta_bar_line()));
        }
        // the header: number, icon, name, M S, volume (press on it and drag up or down: the
        // track moves)
        // (Logic's header at its default 64 pt: the name's caps from 12 pt, the controls' centre
        // line at 41 pt; a taller row keeps the whole block centred, icon included, and a tall
        // one shows the automation / flex pop-ups on a third line: trackhdr::block_layout)
        let extra_line = app.show_automation || app.flex.show;
        let (dy, third_line) = crate::trackhdr::block_layout(rh, extra_line);
        // (automation shown: every row is at least trackarea::AUTO_ROW_H tall, so the three
        // lines always fit; the old two-line form for default-height rows came from a Logic shot
        // whose row was scrolled half out of view, and is gone)
        let row_resp = ui.interact(row, ui.scope_id().with(("trackrow", i)), Sense::click_and_drag());
        // (Shift-click: the track leaves or rejoins the marquee)
        if row_resp.clicked() {
            header_click(app, ui, i);
        }
        // a folder track's header: a double-click opens the Mixer (it has no channel strip)
        if row_resp.double_clicked() && app.project.as_ref().is_some_and(|p| p.tracks.get(i).is_some_and(|t| t.extra.stack.is_some_and(|s| s.kind == lg_core::arrange::StackKind::PackedFolder))) {
            app.bottom = crate::app::Bottom::Mixer;
        }
        if row_resp.secondary_clicked() && !app.ta.selected.contains(&i) {
            crate::trackarea::click_track(app, i, false, false);
        }
        if row_resp.drag_started() && ui.input(|i| i.pointer.press_origin()).is_some_and(|o| o.x > row.min.x + 60.0 && o.y < row.min.y + dy + 30.0) {
            app.ta.reorder = Some((i, ui.input(|i| i.pointer.press_origin()).map_or(row.min.y, |o| o.y)));
            app.selected_track = Some(i);
        }
        if row_resp.drag_stopped() {
            if let (Some((t, _)), Some((_, to, _))) = (app.ta.reorder.take(), reorder) {
                crate::tracksel::move_selected(app, t, to);
            }
        }
        if row_resp.dragged() && app.ta.reorder.is_some() {
            ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
        }
        crate::menus::context_menu(app, &row_resp, "track-header");
        let large = crate::trackarea::large_icons(app) && rh >= 44.0;
        // (the colour bar, the groove track's star, the zoom corner; the number: trackhdr.rs)
        let edge = crate::trackhdr::left_edge(app, ui, &hp, row, i);
        crate::trackhdr::number(app, ui, &hp, row, i, edge, dim);
        let indent = crate::trackarea::header_extras(app, ui, row, i) + edge;
        let stack_shift = if has_stack { 12.0 } else { 0.0 };
        // (Logic: a 26 pt icon centred 47 pt in and 30 pt down)
        let top_h = rh.min(ROW_H);
        let isz = if large { (top_h - 8.0).clamp(34.0, 64.0) } else { 26.0 };
        // (centred in the row, also when the pop-ups take a third line: Logic's Basic Vintage
        // Break at 99 pt has its icon 49 pt down)
        // (automation shown, three lines: Logic 13's icon centred 34.75 pt down a 99 pt row,
        // beside the name and the buttons — ui-automation-shown.png, icon 46-93 px @2x)
        let icon_dy = if third_line && app.show_automation { dy + 2.75 } else { crate::trackhdr::block_layout(rh, false).0 };
        let icon_y = if large { row.min.y + top_h / 2.0 + icon_dy.max(0.0) } else { row.min.y + 30.0 + icon_dy };
        let icon = Rect::from_center_size(pos2(row.min.x + 33.75 + indent + stack_shift + isz / 2.0, icon_y), vec2(isz, isz));
        // (large icons with automation shown: the icon stays above the automation line, whose
        // chevron sits under its centre; no Logic reference for large icons with automation)
        let icon = if large && app.show_automation && third_line {
            let (top, bottom) = (row.min.y + dy + 4.0, row.min.y + dy + 32.0 + 30.5 - 3.0);
            let sz = isz.min(bottom - top);
            Rect::from_center_size(pos2(icon.center().x, (top + bottom) / 2.0), vec2(sz, sz))
        } else {
            icon
        };
        crate::hdrcheck::note(i, "icon", icon);
        // (Track Icons off: none; an icon chosen in the Icon palette over the patch's own)
        let drew = crate::trackhdr::icon(app, ui, &hp, icon, i, large);
        if drew == Some(false) {
            if let Some(tr) = app.project.as_ref().and_then(|p| p.tracks.get(i)) {
                match tr.extra.stack {
                    Some(st) => crate::trackarea::stack_icon(&hp, icon, st.kind),
                    None if large => track_icon_large(&hp, icon, tr),
                    None => track_icon(&hp, icon, tr),
                }
            }
        }
        // (the 26 pt icon's place, also while it is drawn smaller)
        let icon_r = icon;
        let name_x = if drew.is_some() { icon_r.max.x + 12.25 } else { icon_r.min.x };
        // the name: double-click to rename (Return keeps it, Escape doesn't)
        let alt_w = if app.ta.show_alternatives || has_alts { 74.0 } else { 34.0 };
        let name_r = Rect::from_min_size(pos2(name_x - 2.0, row.min.y + dy + 6.0), vec2((row.max.x - name_x - alt_w).max(40.0), 20.0));
        match app.renaming.as_mut() {
            Some((ti, text)) if *ti == i => {
                let te = ui.put(name_r, egui::TextEdit::singleline(text).font(look::semibold(13.0)));
                crate::widgets::focus_once(ui, &te);
                if te.lost_focus() {
                    let (cancel, new) = (ui.input(|i| i.key_pressed(egui::Key::Escape)), text.trim().to_string());
                    app.renaming = None;
                    if !cancel && !new.is_empty() {
                        app.checkpoint("Rename Track");
                        // (several selected tracks take the name: trackops.rs)
                        crate::trackops::renamed(app, i, &new);
                    }
                }
            }
            _ => {
                let shown = crate::envinst::list_name(app, i).unwrap_or_else(|| app.project.as_ref().and_then(|p| p.tracks.get(i)).map_or_else(String::new, |t| t.name.clone()));
                let name_ink = hp.text(pos2(name_x, row.min.y + dy + 16.0), Align2::LEFT_CENTER, ellipsize(&shown, (((row.max.x - name_x - alt_w) / 7.0) as usize).clamp(6, 40)), look::regular(13.5), if dim { look::text_dim() } else { look::text() });
                crate::hdrcheck::note(i, "name", name_ink);
                if let Some(extra) = crate::trackhdr::name_column(app, i) {
                    hp.text(pos2(row.max.x - alt_w - 2.0, row.min.y + dy + 16.0), Align2::RIGHT_CENTER, ellipsize(&extra, 16), look::regular(10.5), look::text_dim());
                }
                let name_resp = ui.interact(name_r, ui.scope_id().with(("trackname", i)), Sense::click());
                // (a click on the name selects the track, as on the rest of the header)
                if name_resp.clicked() {
                    header_click(app, ui, i);
                }
                if name_resp.double_clicked() {
                    if let Some(name) = app.project.as_ref().and_then(|p| p.tracks.get(i)).map(|t| t.name.clone()) {
                        app.renaming = Some((i, name));
                    }
                }
            }
        }
        // the header's buttons, as its configuration shows them (trackhdr.rs): On/Off, M, S,
        // Protect, Freeze, R, I
        let by = row.min.y + dy + 32.0;
        let pressed = crate::trackhdr::buttons(app, ui, row, i, name_x, by);
        let mut changed = pressed.changed;
        crate::hdrcheck::note(i, "buttons", Rect::from_min_max(pos2(name_x, by), pos2(pressed.end_x, by + 18.0)));
        let (mute, solo) = (pressed.mute, pressed.solo);
        // (the controls after the buttons start where they end)
        let bx = pressed.end_x - 98.0;
        // the pan knob at the right (or the send it is set to)
        if app.tm.hdr.pan && !crate::trackhdr::send_knob(app, ui, &hp, row, by, i) {
        let mut pan = t_pan;
        // (Logic's 24.5 pt knob, 11.5 pt from the right: a dark ring with the value arc in
        // green, a grey cap and a white pointer)
        let kc = pos2(row.max.x - 23.75, by + 8.0);
        crate::hdrcheck::note(i, "pan", Rect::from_center_size(kc, vec2(24.5, 24.5)));
        let kresp = ui.interact(Rect::from_center_size(kc, vec2(24.5, 24.5)), ui.scope_id().with(("hpan", i)), Sense::click_and_drag()).on_hover_text(format!("Pan {:+.0}", pan * 64.0));
        hp.circle_filled(kc, 12.25, Color32::from_black_alpha(190));
        let ang = std::f32::consts::PI * (1.5 + 0.75 * pan);
        {
            let up = std::f32::consts::PI * 1.5;
            let (a0, a1) = if (ang - up).abs() < 0.08 { (up - 0.08, up + 0.08) } else { (up.min(ang), up.max(ang)) };
            let n = 16;
            let pts: Vec<egui::Pos2> = (0..=n).map(|k| { let a = a0 + (a1 - a0) * k as f32 / n as f32; kc + vec2(a.cos(), a.sin()) * 10.25 }).collect();
            hp.add(egui::Shape::line(pts, Stroke::new(2.0, Color32::from_rgb(0x79, 0xd4, 0x76))));
        }
        hp.circle_filled(kc, 8.5, Color32::from_gray(0x74));
        // (Logic's cap: a 0.5 pt #a2a2a2 highlight round its top)
        crate::trackhdr::cap_highlight(&hp, kc, 8.5, Color32::from_gray(0xa2));
        let dir = vec2(ang.cos(), ang.sin());
        hp.line_segment([kc + dir * 3.0, kc + dir * 8.0], Stroke::new(1.5, Color32::WHITE));
        if kresp.dragged() {
            pan = (pan - kresp.drag_delta().y / 100.0).clamp(-1.0, 1.0);
            app.help_tag = Some(vec![("Pan".into(), format!("{:+.0}", pan * 64.0))]);
        }
        if kresp.double_clicked() || (kresp.clicked() && ui.input(|i| i.modifiers.alt)) {
            pan = 0.0;
        }
        if pan != t_pan {
            if let Some(tr) = app.project.as_mut().and_then(|p| p.tracks.get_mut(i)) {
                tr.pan = pan;
            }
            crate::automation::record(app, i, crate::automation::PAN, 64.0 + pan * 63.0);
            app.dirty = true;
            app.sync_mix();
        }
        kresp.context_menu_fit(|ui| crate::trackhdr::knob_menu(app, ui));
        }
        // automation shown on a tall row: Logic's Track button after R|I (autohdr.rs), the
        // slider after it
        let tall_auto = app.show_automation && third_line;
        let slider_x = if tall_auto { crate::autohdr::track_button(app, ui, pressed.end_x + 3.0, by + 0.5, 17.5, i, row.max.x - 40.0).max.x + crate::autohdr::SLIDER_GAP } else { bx + 98.0 + 3.0 };
        // volume: a small slider (dB)
        let mut vol = t_vol;
        // (a header too narrow for it: no slider until the header is widened)
        if app.tm.hdr.volume && crate::trackhdr::slider_fits(slider_x, row.max.x) {
        // (Logic: a 20 pt groove 6 pt after the buttons, to 43.5 pt from the right, a 16 pt knob)
        let vr = Rect::from_min_max(pos2(slider_x, by - 1.0), pos2(row.max.x - 43.5, by + 19.0));
        crate::hdrcheck::note(i, "volume", vr);
        let vresp = ui.interact(vr, ui.scope_id().with(("vol", i)), Sense::click_and_drag()).on_hover_text(format!("Volume {vol:.1} dB"));
        let frac = db_to_frac(vol);
        hp.rect_filled(vr, 10.0, look::header_groove());
        let inner = vr.shrink2(vec2(10.0, 0.0));
        crate::trackhdr::volume_meter(app, &hp, inner, i);
        // (no clip LED here: Logic's header slider has none, 31.png)
        // Logic's knob (win-tracks-1-instrument-track.png): #737373 with a 0.5 pt #8c8c8c rim on its
        // upper half and a faint dark shadow line above it
        let kc = pos2(inner.min.x + frac * inner.width(), vr.center().y);
        hp.circle_filled(kc, 8.0, Color32::from_gray(0x73));
        crate::trackhdr::cap_highlight(&hp, kc, 8.0, Color32::from_gray(0x8c));
        if let Some(pp) = vresp.interact_pointer_pos() {
            if vresp.dragged() || vresp.clicked() {
                vol = frac_to_db(((pp.x - vr.min.x - 10.0) / (vr.width() - 20.0)).clamp(0.0, 1.0));
                changed = true;
            }
        }
        if vresp.double_clicked() || (vresp.clicked() && ui.input(|i| i.modifiers.alt)) {
            vol = 0.0;
            changed = true;
        }
        }
        if changed {
            if let Some(tr) = app.project.as_mut().and_then(|p| p.tracks.get_mut(i)) {
                tr.mute = mute;
                tr.solo = solo;
                tr.volume_db = vol;
            }
            // (a plain click on M or S of a selected track: all the selected tracks follow)
            if !ui.input(|i| i.modifiers.command || i.modifiers.alt) && (mute != t_mute || solo != t_solo) {
                crate::tracksel::spread_mute_solo(app, i, (mute != t_mute).then_some(mute), (solo != t_solo).then_some(solo));
            }
            if vol != t_vol {
                crate::automation::record(app, i, crate::automation::VOLUME, crate::automation::db_to_logic(vol));
            }
            any_solo = app.project.as_ref().is_some_and(|p| p.tracks.iter().any(|x| x.solo));
            app.sync_mix();
        }
        // automation shown: the mode and parameter pop-ups in place of the volume slider
        // (on a row tall enough, Logic's third line: under the buttons from the M's left edge to
        // 8 pt from the header's right, 20 pt high, 31 pt below the buttons' top)
        // (Logic 13, ui-automation-shown.png: pills 68-107 px, line 3 130-170 px @2x: 31 pt under
        // the pills' top, 20 pt high, to 13 pt from the header's right; never past the row)
        let line3 = Rect::from_min_max(pos2(name_x, by + 31.0), pos2((row.max.x - if tall_auto { 13.0 } else { 8.0 }).max(name_x + 40.0).min(row.max.x - 4.0), by + 51.0));
        if tall_auto {
            crate::autohdr::line3(app, ui, line3, icon.center().x, i);
            crate::autoext::header_plus(app, ui, row, i);
        } else if app.flex.show && third_line {
            crate::flex::header(app, ui, line3, i);
        } else if app.show_automation {
            let ar = Rect::from_min_size(pos2(bx + 98.0, by), vec2((row.max.x - bx - 138.0).max(90.0), 17.0));
            hp.rect_filled(ar.expand(2.0), 0.0, if selected { look::ta_header_selected() } else { look::ta_header() });
            crate::automation::header(app, ui, ar, i);
            crate::autoext::header_extras(app, ui, row, i);
        } else if app.flex.show {
            // Show Flex Pitch/Time: the flex button and mode pop-up there
            let ar = Rect::from_min_size(pos2(bx + 98.0, by), vec2((row.max.x - bx - 138.0).max(90.0), 17.0));
            hp.rect_filled(ar.expand(2.0), 0.0, if selected { look::ta_header_selected() } else { look::ta_header() });
            crate::flex::header(app, ui, ar, i);
        }
        // the “+” beside Session Player regions (spplus.rs)
        crate::spplus::lane(app, ui, i, Rect::from_min_max(pos2(lanes.min.x, y), pos2(lanes.max.x, y + rh)), &|tick| x_of(tick, scroll));
        // regions
        let n_regions = app.project.as_ref().and_then(|p| p.tracks.get(i)).map_or(0, |t| t.regions.len());
        let track_taken_over = crate::liveloops::takes_over(app, i);
        for ri in 0..n_regions {
            let Some((r_start, r_length, r_looped, r_audio, r_muted)) = app
                .project
                .as_ref()
                .and_then(|p| p.tracks.get(i)?.regions.get(ri))
                .map(|r| (r.start, r.length, r.props.looped, r.audio.is_some(), r.muted))
            else {
                break;
            };
            let x0 = x_of(r_start as f32, scroll);
            let x1 = x_of((r_start + r_length) as f32, scroll);
            // (a looped region shows until its repetitions end, also once it has scrolled away)
            let x_end = if r_looped { x_of(crate::regionops::loop_end(app, i, ri) as f32, scroll).max(x1) } else { x1 };
            if x_end < lanes.min.x || x0 > lanes.max.x {
                continue;
            }
            // (Logic: regions fill the row, 1 pt clear of the line under it)
            let rr = Rect::from_min_max(pos2(x0, y + 1.0), pos2(x1.max(x0 + 4.0), y + rh - 1.0));
            let sel = app.selected_region == Some((i, ri)) || app.selected_regions.contains(&(i, ri));
            if r_looped {
                let xo = move |tick: f32| x_of(tick, scroll);
                crate::regionops::draw_loops(app, &lp, rr, i, ri, &xo);
            }
            if r_audio {
                // (its file, decoded once, for the waveform: regiontrim.rs)
                crate::regiontrim::ensure_loaded(app, i, ri);
            }
            // (Logic: a muted region grey with a dot in its colour before the name; on a muted
            // track, or one muted by another's solo, grey with the name in colour; on a track
            // turned off, grey with a grey name)
            let ml = if t_off {
                MuteLook::Off
            } else if r_muted {
                MuteLook::Region
            } else if mute || track_taken_over || any_solo && !solo {
                MuteLook::Track
            } else {
                MuteLook::None
            };
            if let Some(r) = app.project.as_ref().and_then(|p| p.tracks.get(i)?.regions.get(ri)) {
                draw_region(&lp, rr, r, t_kind, sel, ml, app, (i, ri));
            }
            crate::flex::draw_region(app, &lp, rr, i, ri);
            crate::flextool::draw_transients(app, &lp, rr, i, ri);
            if let Some((rt, rri, text)) = app.renaming_region.as_mut().filter(|x| x.0 == i && x.1 == ri) {
                let (rt, rri) = (*rt, *rri);
                let er = Rect::from_min_size(rr.min, vec2(rr.width().max(120.0), 18.0));
                let te = ui.put(er, egui::TextEdit::singleline(text).font(look::regular(11.0)));
                crate::widgets::focus_once(ui, &te);
                if te.lost_focus() {
                    let name = text.clone();
                    app.renaming_region = None;
                    app.checkpoint("Rename Region");
                    // several selected: all get the name (a number at its end counts up)
                    let mut sel = app.region_selection();
                    if !sel.contains(&(rt, rri)) {
                        sel = vec![(rt, rri)];
                    }
                    crate::regconvert::rename_all(app, &sel, &name);
                    app.after_edit();
                }
            }
            let resp = ui.interact(rr.intersect(lanes), ui.scope_id().with(("region", i, ri)), Sense::click_and_drag());
            // the Gain tool: the region's gain shown on hover, dragged up or down
            crate::regionparams::gain_hover(app, ui, rr, i, ri, resp.hovered());
            // the Solo tool: plays while held (regsolo.rs)
            if app.tool == Tool::Solo && resp.is_pointer_button_down_on() && !crate::regsolo::holding(app) {
                let tick = resp.interact_pointer_pos().map(|pp| ((pp.x - lanes.min.x) / px_per_tick + scroll * bar_t).max(0.0) as u32);
                let alt = ui.input(|i| i.modifiers.alt);
                crate::regsolo::hold_start(app, i, ri, tick, alt);
                if let (Some(pp), Some(tk)) = (resp.interact_pointer_pos(), tick) {
                    crate::regsolo::scrub_from(app, pp.x, tk as f64, px_per_tick);
                }
            }
            if resp.hovered() {
                ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
            }
            // the Flex tool, and Pointer clicks in Flex view (flextool.rs)
            let flex_took = crate::flextool::region_ui(app, ui, &resp, rr, i, ri);
            if !flex_took && (resp.drag_started() || resp.clicked() || resp.double_clicked()) {
                region_pressed = Some((i, ri, resp.double_clicked(), resp.drag_started(), resp.interact_pointer_pos()));
            }
            // right-click: selects it, then Logic's region menu
            if resp.secondary_clicked() {
                app.selected_region = Some((i, ri));
                app.selected_track = Some(i);
            }
            crate::menus::context_menu(app, &resp, if r_audio { "region-audio" } else { "region-midi" });
            crate::flex::region_pitch_ui(app, ui, rr, i, ri);
            crate::sliprot::region_ui(app, ui, rr, i, ri);
            if resp.dragged() && !crate::regionparams::gain_drag(app, resp.drag_delta().y, ui.input(|i| i.modifiers.shift)) && !crate::sliprot::drag(app, resp.drag_delta().x / px_per_tick) {
                // (the drag's region: with Option it is the copy, while the pointer is still over
                // the original)
                if let (Some(Drag::Region { track, region, from_tick, start }), Some(pp)) = (app.drag, resp.interact_pointer_pos()) {
                    if track == i {
                        let ri = region;
                        let tick = (pp.x - lanes.min.x) / px_per_tick + scroll * bar_t;
                        // (Shift limits the drag to its first direction, as Logic's; it keeps
                        // the snap: Control / Control-Shift go finer, below)
                        let free = false;
                        let raw = start as f32 + tick - from_tick;
                        let new = crate::arranging::snap_region(app, raw, start, px_per_tick, free);
                        // Control: by divisions, Control-Shift: by ticks; Limit Dragging to One
                        // Direction (regionparams.rs)
                        let new = crate::regionparams::drag_snap(app, ui, raw, start).unwrap_or(new);
                        let new = if crate::regionparams::drag_axis(app, ui) == Some(false) { start } else { new };
                        // Alignment Guides: the region's edges snap to other regions' edges near
                        // them, a guide line shown (settings8.rs)
                        let new = crate::settings8::align_guides(app, &ui.painter_at(lanes), track, ri, new, px_per_tick, &|tk: u32| x_of(tk as f32, scroll), lanes);
                        move_region(app, track, ri, new);
                        // across tracks: shown on the track under the pointer, moved there on release
                        let under = crate::trackarea::row_at(&rows, pp.y - headers.min.y + app.scroll_y).map(|r| r.t).filter(|&to| to != track);
                        let mut tag = vec![("Position:".into(), crate::app::bbdt(new, sig))];
                        if let Some(to) = under {
                            if let Some(row) = rows.iter().find(|r| r.t == to) {
                                let y = headers.min.y + row.y - app.scroll_y;
                                let len = app.project.as_ref().and_then(|p| p.tracks.get(track)?.regions.get(ri)).map_or(0, |x| x.length);
                                let ghost = Rect::from_min_max(pos2(x_of(new as f32, scroll), y + 2.0), pos2(x_of((new + len) as f32, scroll), y + row.h - 2.0));
                                ui.painter_at(lanes).rect_stroke(ghost, 4.0, Stroke::new(1.5, Color32::WHITE), egui::StrokeKind::Inside);
                            }
                            tag.push(("Track:".into(), app.project.as_ref().and_then(|p| p.tracks.get(to)).map_or(String::new(), |t| t.name.clone())));
                        }
                        app.help_tag = Some(tag);
                    }
                }
            }
            if resp.drag_stopped() {
                crate::regionparams::gain_end(app);
                crate::sliprot::release(app);
                // the Drag mode (No Overlap, X-Fade, Shuffle…) on the track it ended on
                // (dropped on the Browser: it stays on its track, brdrop.rs)
                // (dropped on the Chord track: it goes back; Chord ID adds its chords there)
                let chord_drop = match (app.drag, resp.interact_pointer_pos().or(ui.ctx().pointer_latest_pos())) {
                    (Some(Drag::Region { track, region, start, .. }), Some(pp)) if crate::chordid::over_chord_lane(pp) => {
                        move_region(app, track, region, start);
                        crate::chordid::region_dropped(app, pp, track, region)
                    }
                    _ => false,
                };
                if let Some(Drag::Region { track, region, start, .. }) = app.drag.filter(|_| !chord_drop && !crate::brdrop::over_browser(ui.ctx())) {
                    let under = resp.interact_pointer_pos().or(ui.ctx().pointer_latest_pos()).and_then(|pp| crate::trackarea::row_at(&rows, pp.y - headers.min.y + app.scroll_y)).map(|r| r.t);
                    let under = under.filter(|_| crate::regionparams::drag_axis(app, ui) != Some(true));
                    // dropped below the last track: a new track of the region's type takes it
                    let under = under.or_else(|| {
                        let pp = resp.interact_pointer_pos().or(ui.ctx().pointer_latest_pos())?;
                        let end = rows.last().map_or(0.0, |r| r.y + r.h) - app.scroll_y + headers.min.y;
                        (pp.y > end + 4.0 && lanes.x_range().contains(pp.x) && crate::regionparams::drag_axis(app, ui) != Some(true)).then(|| crate::settings8::track_for_region(app, track, region)).flatten()
                    });
                    app.rp.axis = None;
                    // (onto a folder: the regions go into it; a folder onto a track: it plays
                    // there — folders2.rs)
                    let folded = under.filter(|&to| to != track).is_some_and(|to| crate::folders2::drop_dragged(app, track, region, to));
                    if !folded {
                        let (t2, r2) = match under.filter(|&to| to != track).and_then(|to| crate::arranging::move_to_track(app, track, region, to).map(|k| (to, k))) {
                            Some(x) => x,
                            None => (track, region),
                        };
                        crate::autoext::region_moved(app, track, start, t2, r2);
                        // (Shuffle modes: dragged over another region, the two swap places)
                        let r2 = crate::arranging::shuffle_swap(app, track, start, t2, r2);
                        crate::arranging::after_move(app, t2, r2);
                    }
                }
                app.drag = None;
                app.load_engine();
            }
            // the right edge's lower half: drag to change the length (snaps to beats; Shift:
            // free); its upper half loops the region (Logic's loop cursor)
            let edge = Rect::from_min_max(pos2(rr.max.x - 6.0, rr.center().y), pos2(rr.max.x + 2.0, rr.max.y)).intersect(lanes);
            let eresp = ui.interact(edge, ui.scope_id().with(("region-end", i, ri)), Sense::drag());
            if eresp.hovered() || eresp.dragged() {
                ui.ctx().set_cursor_icon(CursorIcon::ResizeHorizontal);
            }
            if eresp.drag_started() {
                app.checkpoint("Resize Region");
                app.selected_region = Some((i, ri));
                app.drag = Some(Drag::RegionEnd { track: i, region: ri, length: r_length });
            }
            if let (true, Some(Drag::RegionEnd { track, region, .. }), Some(pp)) = (eresp.dragged(), app.drag, eresp.interact_pointer_pos()) {
                if track == i && region == ri {
                    let tick = (pp.x - lanes.min.x) / px_per_tick + scroll * bar_t;
                    let beat = bar_t / app.project.as_ref().map_or(4.0, |p| p.signature.0 as f32);
                    let free = ui.input(|i| i.modifiers.shift);
                    let end = if free { tick } else { crate::arranging::snap_tick(app, tick, px_per_tick) };
                    let mut len = (end - r_start as f32).max(if free { 10.0 } else { beat.min(crate::arranging::snap_grid(app, px_per_tick)) }) as u32;
                    // audio: not past its file's end (Option stretches instead)
                    if !ui.input(|i| i.modifiers.alt) {
                        if let Some(max) = crate::regiontrim::end_limit(app, i, ri) {
                            len = len.min((max - r_start as f64).round().max(1.0) as u32);
                        }
                    }
                    if let Some(rg) = app.project.as_mut().and_then(|p| p.tracks.get_mut(i)).and_then(|t| t.regions.get_mut(ri)) {
                        rg.length = len;
                    }
                    app.help_tag = Some(vec![("Length Change:".into(), String::new()), ("Position:".into(), crate::app::bbdt(r_start + len, sig)), ("Length:".into(), crate::app::bbdt_len(len, sig))]);
                }
            }
            if eresp.drag_stopped() {
                if let Some(Drag::RegionEnd { track, region, length }) = app.drag {
                    // Option-Shift: every selected region gets this one's length (absolute)
                    if ui.input(|i| i.modifiers.alt && i.modifiers.shift) {
                        crate::regconvert::same_length(app, track, region);
                    } else if ui.input(|i| i.modifiers.alt) {
                        // Option: time stretch (stretch.rs)
                        crate::stretch::option_resize(app, track, region, length);
                    } else {
                        crate::arranging::after_resize(app, track, region, length);
                        if let Some((t2, r2)) = app.selected_region.filter(|x| x.0 == track) {
                            crate::regiontrim::after_trim(app, &ui.ctx().clone(), t2, r2);
                        }
                    }
                }
                app.drag = None;
                app.load_engine();
            }
            {
                let to = move |x: f32| (x - lanes.min.x) / px_per_tick + scroll * bar_t;
                let xo = move |tick: f32| x_of(tick, scroll);
                // the left edge's lower half: trim the start (regiontrim.rs)
                crate::regiontrim::left_edge(app, ui, rr, lanes, i, ri, &to, px_per_tick);
                crate::regionops::loop_handle(app, ui, rr, lanes, i, ri, &to);
                let tool = if ui.input(|i| i.modifiers.command) { app.cmd_tool } else { app.tool };
                if !app.show_automation {
                    crate::regionops::fades(app, ui, rr, lanes, i, ri, tool, &xo, &to);
                }
            }
        }
        // Grid Lines Placement Foreground: the bar lines over the regions too
        if tv.foreground && crate::tview::grid_lines() {
            for &x in &bar_xs {
                lp.vline(x, lane.min.y..=lane.max.y - 1.0, Stroke::new(1.0, look::ta_bar_line()));
            }
        }
        // a stack's main track: its subtracks' regions (closed), a folder's region
        if has_stack {
            let xo = move |tick: f32| x_of(tick, scroll);
            crate::trackarea::stack_lane(app, ui, lane, lanes, i, &xo);
        }
        // what's being recorded onto the track, its take folders
        if lane.intersects(lanes) {
            crate::recording::lane(app, ui, lane.intersect(lanes), i, lanes.min.x, scroll * bar_t, px_per_tick);
        }
        // the automation lane over the row (it takes the clicks while it shows, as Logic's)
        if app.show_automation && lane.intersects(lanes) {
            let xo = move |tick: f32| x_of(tick, scroll);
            let to = move |x: f32| (x - lanes.min.x) / px_per_tick + scroll * bar_t;
            crate::automation::lane(app, ui, lane.intersect(lanes), i, &xo, &to);
            // (Option over a region's upper right edge: the Loop tool, even over automation)
            if ui.input(|inp| inp.modifiers.alt) {
                let spans: Vec<(usize, u32, u32)> = app.project.as_ref().map(|p| p.tracks[i].regions.iter().enumerate().map(|(k, g)| (k, g.start, g.start + g.length)).collect()).unwrap_or_default();
                for (ri, a, b) in spans {
                    let rr = Rect::from_min_max(pos2(xo(a as f32), lane.min.y), pos2(xo(b as f32), lane.max.y));
                    if rr.intersects(lanes) {
                        ui.push_id(("auto-loop", i, ri), |ui| crate::regionops::loop_handle(app, ui, rr, lanes, i, ri, &to));
                    }
                }
            }
        }
        if asub > 0.0 {
            let xo = move |tick: f32| x_of(tick, scroll);
            let to = move |x: f32| (x - lanes.min.x) / px_per_tick + scroll * bar_t;
            crate::autoext::subtracks(app, ui, (row.min.x, row.max.x), lanes, y + rh, i, &xo, &to);
        }
        if crate::altrows::h(app, i) > 0.0 {
            let xo = move |tick: f32| x_of(tick, scroll);
            let to = move |x: f32| (x - lanes.min.x) / px_per_tick + scroll * bar_t;
            crate::altrows::rows(app, ui, (row.min.x, row.max.x), lanes, y + rh + asub, i, &xo, &to);
        }
    }
    ui.set_clip_rect(rows_clip_saved);
    crate::hdrcheck::flush(app.show_automation);
    // the empty header area under the tracks (double-click: a track like the selected one)
    crate::trackhdr::below_headers(app, ui, Rect::from_min_max(pos2(headers.min.x, (headers.min.y + rows_h - app.scroll_y).max(headers.min.y)), headers.max));
    // the Marquee tool (or a marquee already made): a time range over tracks
    {
        let tool = if ui.input(|i| i.modifiers.command) { app.cmd_tool } else { app.tool };
        let to = move |x: f32| (x - lanes.min.x) / px_per_tick + scroll * bar_t;
        let xo = move |tick: f32| x_of(tick, scroll);
        // (Settings ▸ General ▸ Editing ▸ Marquee tool click zones: the Pointer over a region's
        // lower half is the Marquee tool; settings8.rs)
        let zone = tool == Tool::Pointer && crate::settings8::marquee_zone(app, ui, lanes, headers.min.y, &rows, &xo);
        crate::regionops::marquee(app, ui, lanes, headers.min.y, &rows, &to, &xo, tool == Tool::Marquee || zone);
        // the pointer takes the tool's shape over the lanes, as in the Piano Roll (rolltools.rs)
        if let Some(h) = ui.input(|i| i.pointer.hover_pos()).filter(|h| lanes.contains(*h)) {
            if ui.ctx().layer_id_at(h).is_none_or(|l| l.order == egui::Order::Background) {
                crate::rolltools::cursor(ui.ctx(), tool, h);
            }
        }
    }
    // drags on the empty lanes: the rubber band, the Zoom tool (lanedrag.rs)
    let zoomed_back = region_pressed.is_none() && crate::lanedrag::handle(app, ui, &empty, lanes, headers.min.y, &rows, bar_t);
    // inside a folder: double-click the empty background to go out (Logic's folder level)
    // the Output track under the last track (outtrack.rs)
    {
        let y = headers.min.y + rows_h - app.scroll_y;
        let header = Rect::from_min_max(pos2(headers.min.x, y), pos2(headers.max.x, y + crate::outtrack::ROW_H));
        let lane = Rect::from_min_max(pos2(lanes.min.x, y), pos2(lanes.max.x, y + crate::outtrack::ROW_H));
        if header.min.y < headers.max.y {
            crate::outtrack::draw(app, ui, header.intersect(headers), lane.intersect(lanes));
        }
    }
    if empty.double_clicked() && region_pressed.is_none() && ui.input(|i| i.modifiers.shift && !i.modifiers.command) {
        // Shift-double-click on the background: playback starts from the click position
        if let Some(pp) = empty_press {
            app.locate((((pp.x - lanes.min.x) / px_per_tick + scroll * bar_t).max(0.0) as u32) as f64);
            if !app.playing() {
                app.play_stop();
            }
        }
    } else if empty.double_clicked() && region_pressed.is_none() && app.tool == Tool::Pointer && crate::trackarea::inside(app).is_some() {
        crate::trackarea::command(app, "Go Out of Folder or Region");
    }
    // click on an empty lane: nothing selected; with the Pencil, a new empty region of a bar
    if empty.clicked() && region_pressed.is_none() && !zoomed_back && ui.input(|i| i.modifiers.shift && !i.modifiers.command) && app.tool == Tool::Pointer {
        // Shift-click a track lane: the playhead moves there
        if let Some(pp) = empty_press {
            app.locate((((pp.x - lanes.min.x) / px_per_tick + scroll * bar_t).max(0.0) as u32) as f64);
        }
    } else if empty.clicked() && region_pressed.is_none() && !zoomed_back {
        let tool = if ui.input(|i| i.modifiers.command) { app.cmd_tool } else { app.tool };
        // (where the button went down, as the Piano Roll's Pencil: rolltools.rs)
        let pp = empty_press;
        let row = pp.and_then(|pp| crate::trackarea::row_at(&rows, pp.y - headers.min.y + app.scroll_y)).map(|r| r.t);
        let row_meta = row.and_then(|t| {
            app.project
                .as_ref()
                .and_then(|p| p.tracks.get(t))
                .filter(|tr| tr.extra.stack.is_none())
                .map(|tr| (t, tr.kind, tr.extra.set.default_region))
        });
        if let (Tool::Pencil, Some(pp), Some((t, tr_kind, def_kind))) = (tool, pp, row_meta) {
            if tr_kind != TrackKind::Audio {
                // (the bar at or before the tip; a bar line in the pointer's pixel counts as at it)
                let axis = crate::rolltools::Axis { left: lanes.min.x, scroll, bar_w: px_per_tick * bar_t, bar_t };
                let bar = bar_t as u32;
                let start = axis.snap_floor(pp.x, Some(bar_t), 1.0 / ui.ctx().pixels_per_point()) as u32;
                // (the track's Default Region Type: a pattern region on a Pattern track)
                if def_kind == lg_core::trackmix::RegionType::Pattern {
                    crate::stepseq::new_pattern_region(app, &ui.ctx().clone(), t, start);
                } else if def_kind == lg_core::trackmix::RegionType::SessionPlayer {
                    // (a Session Player track: a Session Player region, a bar long)
                    app.checkpoint("Create Session Player Region");
                    if let Some(r) = crate::spx::new_region(app, t, start, bar, None) {
                        app.selected_track = Some(t);
                        app.selected_region = Some((t, r));
                        app.load_engine();
                    }
                } else if let Some(tr) = {
                    app.checkpoint("Create Region");
                    app.project.as_mut().and_then(|p| p.tracks.get_mut(t))
                } {
                    let name = tr.name.clone();
                    tr.regions.push(lg_core::Region { name, start, length: bar, notes: Vec::new(), audio: None, muted: false, source: None, origin: None, props: Default::default(), ext: Default::default() });
                    let r = tr.regions.len() - 1;
                    app.selected_track = Some(t);
                    app.selected_region = Some((t, r));
                }
                app.after_edit();
            } else if ui.input(|i| i.modifiers.shift) {
                // Shift-click with the Pencil on an audio track: an audio file to add there, as a
                // region at the bar at or before the click
                let axis = crate::rolltools::Axis { left: lanes.min.x, scroll, bar_w: px_per_tick * bar_t, bar_t };
                let start = axis.snap_floor(pp.x, Some(bar_t), 1.0 / ui.ctx().pixels_per_point()) as u32;
                let file = if app.automated { None } else { kn_ui::files::FileDialog::new().set_title("Add Audio File").add_filter("Audio", crate::soundlib::AUDIO_EXT).pick_file() };
                if let Some(f) = file {
                    pencil_audio(app, t, start, &f);
                }
            }
        } else {
            app.selected_region = None;
            app.selected_regions.clear();
            app.selected_notes.clear();
            app.ta.auto.sel = None;
            app.ta.regions.marquee = None;
        }
    }
    tool_menu(app, ui);
    crate::trackarea::dialogs(app, ui.ctx());
    crate::regionops::dialogs(app, ui.ctx());
    if let Some((t, r, double, drag, pp)) = region_pressed {
        // (Settings ▸ Select tracks on region/marquee selection)
        if crate::prefs::region_selects_track(app) || app.selected_track.is_none() {
            app.selected_track = Some(t);
            if !app.ta.selected.contains(&t) {
                app.ta.selected = vec![t];
            }
        }
        // Command-Option-click: a marquee over the whole region
        if !drag && !double && ui.input(|i| i.modifiers.command && i.modifiers.alt && !i.modifiers.shift) {
            if let Some(tk) = pp.map(|pp| ((pp.x - lanes.min.x) / px_per_tick + scroll * bar_t).max(0.0) as u32) {
                if crate::settings8::region_marquee(app, t, tk, false) {
                    return;
                }
            }
        }
        // Shift-double-click: every region on the track lane
        if double && ui.input(|i| i.modifiers.shift) && !drag {
            let n = app.project.as_ref().and_then(|p| p.tracks.get(t)).map_or(0, |tr| tr.regions.len());
            app.selected_regions = (0..n).map(|k| (t, k)).collect();
            app.selected_region = Some((t, r));
            return;
        }
        // Shift-click adds or removes a region from the selection (Logic); with the Join tool
        // it joins the selected regions with the clicked one (region_tool)
        let glue = (if ui.input(|i| i.modifiers.command) { app.cmd_tool } else { app.tool }) == Tool::Glue;
        if ui.input(|i| i.modifiers.shift) && !drag && !glue {
            if let Some(k) = app.selected_regions.iter().position(|x| *x == (t, r)) {
                app.selected_regions.remove(k);
            } else {
                app.selected_regions.push((t, r));
            }
            app.selected_region = app.selected_regions.last().copied();
            crate::regionparams::solo_on_select(app, t, r);
            return;
        }
        // the tool in hand (Command held: the Command-click tool)
        let tool = if ui.input(|i| i.modifiers.command) { app.cmd_tool } else { app.tool };
        let click_tick = pp.map(|pp| ((pp.x - lanes.min.x) / px_per_tick + scroll * bar_t).max(0.0) as u32);
        if !drag && tool != Tool::Pointer {
            if region_tool(app, ui, tool, t, r, click_tick, pp) {
                return;
            }
        }
        // (a region clicked: the marquee and any selected automation points go, as in Logic;
        // Delete removed what the marquee left behind instead of the region, issue 21)
        app.ta.regions.marquee = None;
        app.ta.auto.sel = None;
        if !app.selected_regions.contains(&(t, r)) {
            app.selected_regions = vec![(t, r)];
        }
        app.selected_region = Some((t, r));
        if !drag && !double {
            crate::regionparams::solo_on_select(app, t, r);
        }
        // (a rotated region's folder: both its parts)
        crate::sliprot::select_fold(app, t, r);
        // (an alias: create and edit a real copy, or edit the original? aliasdlg.rs)
        if double && crate::aliasdlg::intercept_open(app, t, r) {
            return;
        }
        let midi = app.project.as_ref().and_then(|p| p.tracks.get(t)).is_some_and(|tr| tr.kind == lg_core::TrackKind::Instrument);
        if double && midi && ui.input(|i| i.modifiers.alt) {
            // Option-double-click a MIDI region: the Piano Roll as a window of its own
            app.selected_region = Some((t, r));
            crate::edwindow::command(app, "Open Piano Roll");
        } else if double {
            app.bottom = crate::app::Bottom::PianoRoll;
            // a MIDI region: the editor Settings ▸ Double-Clicking a MIDI Region Opens names
            if midi {
                crate::prefs::open_midi_region(app, &ui.ctx().clone());
            } else if ui.input(|i| i.modifiers.alt) {
                // Option-double-click an audio region: the Audio File Editor as a window
                crate::edwindow::open(crate::edwindow::Kind::AudioFile);
            }
        }
        app.center_roll(t, r);
        if drag && tool == Tool::Gain {
            // on a marquee: the region is split at its borders first, the part inside gets the gain
            let tick = pp.map(|pp| ((pp.x - lanes.min.x) / px_per_tick + scroll * bar_t).max(0.0) as u32);
            let r = tick.and_then(|k| crate::arrange8::gain_marquee_split(app, t, k)).unwrap_or(r);
            crate::regionparams::gain_start(app, t, r);
            return;
        }
        if drag && crate::sliprot::press(app, tool, t, r, px_per_tick) {
            return;
        }
        if drag && tool == Tool::Scissors {
            // dragging with the Scissors scrubs; the cut falls where the button is released
            crate::settings8::scissors_start(app, t, r, pp.map(|pp| (pp.x - lanes.min.x) / px_per_tick + scroll * bar_t));
            return;
        }
        if drag {
            // Option-drag: a copy moves, the original stays (Logic)
            let copy = ui.input(|i| i.modifiers.alt);
            let alias = copy && ui.input(|i| i.modifiers.shift);
            app.checkpoint(if alias { "Make Alias" } else if copy { "Copy Region" } else { "Move Region" });
            let mut r = r;
            if alias {
                // Option-Shift: an alias (MIDI) or a clone (audio) moves (arranging.rs)
                if let Some(k) = crate::arranging::alias_for_drag(app, t, r) {
                    r = k;
                    app.selected_region = Some((t, r));
                }
            } else if copy {
                let named = app.project.as_ref().and_then(|p| p.tracks.get(t)?.regions.get(r)).map(|g| crate::b28c::copy_name(app, g));
                if let Some(tr) = app.project.as_mut().and_then(|p| p.tracks.get_mut(t)) {
                    if let Some(mut rg) = tr.regions.get(r).cloned() {
                        rg.origin = rg.source.or(rg.origin);
                        rg.source = None;
                        if let Some(n) = named {
                            rg.name = n;
                        }
                        tr.regions.push(rg);
                        r = tr.regions.len() - 1;
                        app.selected_region = Some((t, r));
                    }
                }
            }
            if let (Some(pp), Some(start)) = (pp, app.project.as_ref().and_then(|p| p.tracks.get(t)).and_then(|tr| tr.regions.get(r)).map(|x| x.start)) {
                let tick = (pp.x - lanes.min.x) / px_per_tick + scroll * bar_t;
                app.drag = Some(Drag::Region { track: t, region: r, from_tick: tick, start });
            }
        }
    }
    crate::settings8::scissors_drag(app, ui, lanes.min.x, px_per_tick, scroll * bar_t);
    // the playhead
    let ph = x_of(app.position() as f32, scroll);
    if ph >= lanes.min.x && ph <= lanes.max.x {
        // (Logic: a dotted grey line through the bar numbers, a solid white one from the lower
        // strip down, and a grey pin-shaped head in the lower strip)
        let full = ui.painter_at(Rect::from_min_max(ruler.min, area.max));
        let mut dy = ruler.min.y;
        while dy < ruler.min.y + 20.0 {
            full.vline(ph, dy..=dy + 1.0, Stroke::new(1.0, Color32::from_gray(0x80)));
            dy += 3.0;
        }
        full.vline(ph, ruler.min.y + 20.0..=area.max.y, Stroke::new(crate::prefs::playhead_width(), if kn_ui::theme::is_light() { look::playhead() } else { Color32::WHITE }));
        let top = ruler.min.y + 21.0;
        full.add(egui::Shape::convex_polygon(playhead_head(ph, top), Color32::from_gray(0x79), Stroke::NONE));
        // (a 0.5 pt bright rim along the top edge, #d2d2d2, softer into the round corners)
        full.line_segment([pos2(ph - 5.5, top + 0.25), pos2(ph + 5.5, top + 0.25)], Stroke::new(0.5, Color32::from_gray(0xd2)));
        for sx in [-1.0f32, 1.0] {
            full.line_segment([pos2(ph + sx * 5.5, top + 0.25), pos2(ph + sx * 7.25, top + 1.5)], Stroke::new(0.5, Color32::from_gray(0xaa)));
        }
        full.vline(ph, top..=top + 17.5, Stroke::new(crate::prefs::playhead_width(), if kn_ui::theme::is_light() { look::playhead() } else { Color32::WHITE }));
    }
    crate::scrollnum::draw(ui, lanes);
    crate::tscroll::bars(app, ui, lanes);
    // follow the playhead while playing (Logic's Catch; Scroll in Play: nav.rs)
    app.nav.lanes_h = lanes.height();
    crate::windows::area(app, ruler, "ruler");
    crate::windows::area(app, headers, "headers");
    crate::windows::area(app, lanes, "lanes");
    app.nav.tracks_rect = Rect::from_min_max(headers.min, lanes.max);
    app.nav.lanes_x = lanes.min.x;
    crate::nav::follow_playhead(app, lanes.width() / app.bar_w);
    if grid_w > 0.0 {
        crate::liveloops::show_grid(app, ui, Rect::from_min_max(pos2(head.max.x, local.max.y), pos2(head.max.x + grid_w, area.max.y)), headers.min.y);
    }
    // the divider between headers and lanes: drag to widen the headers (265–547 pt)
    p.vline(head.max.x, area.min.y + LOCAL_H..=area.max.y, Stroke::new(1.0, look::ta_seam()));
    let edge = Rect::from_min_max(pos2(head.max.x - 3.0, head.max.y), pos2(head.max.x + 3.0, area.max.y));
    let e = ui.interact(edge, ui.scope_id().with("header-edge"), Sense::drag());
    if e.hovered() || e.dragged() {
        ui.ctx().set_cursor_icon(CursorIcon::ResizeHorizontal);
    }
    if let (true, Some(pp)) = (e.dragged(), e.interact_pointer_pos()) {
        app.header_w = (pp.x - area.min.x).clamp(HEADER_W, 547.0);
    }
}

/// Logic's playhead head in the ruler's lower strip (win-tracks-1-instrument-track.png @2x): a shield
/// 15 pt wide, straight sides for 11 pt under 1.5 pt round top corners, then a curved taper to a point
/// 17 pt below its top.
pub fn playhead_head(x: f32, top: f32) -> Vec<egui::Pos2> {
    const HALF: [(f32, f32); 11] = [(0.0, 6.0), (1.0, 7.25), (1.5, 7.5), (11.0, 7.5), (12.0, 6.75), (13.0, 5.75), (14.0, 4.5), (15.0, 3.25), (16.0, 1.75), (16.5, 0.75), (17.0, 0.0)];
    let mut pts: Vec<egui::Pos2> = HALF.iter().map(|&(y, w)| pos2(x + w, top + y)).collect();
    pts.extend(HALF.iter().rev().filter(|&&(_, w)| w > 0.0).map(|&(y, w)| pos2(x - w, top + y)));
    pts
}

fn zoom_at(app: &mut App, factor: f32, at_x: f32, lanes_x: f32) {
    // (the pointer near the playhead: the zoom centres on the playhead)
    let ph_x = lanes_x + (app.position() as f32 / app.bar_ticks().max(1) as f32 - app.scroll_x) * app.bar_w;
    let at_x = if (at_x - ph_x).abs() < 16.0 { ph_x } else { at_x };
    let bar_at = (at_x - lanes_x) / app.bar_w + app.scroll_x;
    app.bar_w = (app.bar_w * factor).clamp(8.0, 1200.0);
    app.scroll_x = (bar_at - (at_x - lanes_x) / app.bar_w).max(crate::projend::min_scroll(app));
}

fn move_region(app: &mut App, t: usize, r: usize, start: u32) {
    let Some(rg) = app.project.as_mut().and_then(|p| p.tracks.get_mut(t)).and_then(|tr| tr.regions.get_mut(r)) else { return };
    // (Lock Time Position: it stays)
    if crate::regionparams::locked(rg) {
        return;
    }
    let d = start as i64 - rg.start as i64;
    if d == 0 {
        return;
    }
    rg.start = start;
    for n in &mut rg.notes {
        n.pos = (n.pos as i64 + d).max(0) as u32;
    }
}


/// How a region shows being silent.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum MuteLook {
    None,
    /// The region muted: grey, a grey name after a dot in its colour.
    Region,
    /// Its track muted (or muted by another track's solo): grey, the name in colour.
    Track,
    /// Its track turned off: grey, the name grey.
    Off,
}

fn draw_region(p: &egui::Painter, r: Rect, region: &lg_core::Region, kind: TrackKind, selected: bool, ml: MuteLook, app: &App, at: (usize, usize)) {
    let own = crate::regionparams::region_color(app, region, kind);
    let muted = ml != MuteLook::None;
    let base = if muted { Color32::from_gray(110) } else { own };
    // Logic (ui-tracks-with-pianoroll.png, …-markers-tempo-signature.png): an opaque body in the
    // colour with 3 pt corners and a dark 1 pt outline; the name in light text on the body. A
    // selected region: an 18 pt name bar in the colour's light tint with dark text, and a 1 pt
    // light border. Notes and waveforms in the light tint.
    let body = base;
    let light = look::region_light(base);
    p.rect_stroke(r, 3.0, Stroke::new(1.0, Color32::from_black_alpha(200)), egui::StrokeKind::Outside);
    p.rect_filled(r, 3.0, body);
    let header = Rect::from_min_size(r.min, vec2(r.width(), 18.0_f32.min(r.height() * 0.45)));
    if selected {
        p.rect_filled(header, egui::CornerRadius { nw: 3, ne: 3, sw: 0, se: 0 }, light);
        p.rect_stroke(r, 3.0, Stroke::new(1.0, light), egui::StrokeKind::Inside);
    }
    let name_col = match ml {
        _ if selected => look::region_dark(base),
        MuteLook::Track => look::region_light(own),
        MuteLook::Off | MuteLook::Region => Color32::from_gray(0x9a),
        _ => Color32::from_rgb(0xf2, 0xf2, 0xf4),
    };
    if r.width() > 24.0 {
        // an alias (or clone): its name in italics, and its parent's name under its own when
        // zoomed in
        let alias = region.ext.alias_of != 0;
        let name = if alias { (if region.name.is_empty() { &region.ext.parent_name } else { &region.name }).clone() } else { region.name.clone() };
        // (a muted region: its name after a small dot in the region's colour)
        let hp = p.with_clip_rect(header.shrink2(vec2(1.0, 0.0)));
        let mut nx = header.min.x + 5.0;
        if region.muted {
            hp.circle_filled(pos2(nx + 2.5, header.center().y), 2.5, look::region_light(own));
            nx += 8.0;
        }
        // (an SMPTE-locked region: a padlock before its name)
        if region.props.locked {
            crate::glyphs::paint(&hp, Rect::from_center_size(pos2(nx + 4.5, header.center().y), vec2(10.0, 10.0)), crate::glyphs::ph_fill::LOCK_SIMPLE, 10.0, name_col);
            nx += 11.0;
        }
        if alias {
            let mut job = egui::text::LayoutJob::default();
            job.append(&name, 0.0, egui::TextFormat { font_id: look::regular(11.0), color: name_col, italics: true, ..Default::default() });
            let g = p.layout_job(job);
            nx += g.size().x;
            hp.galley(pos2(nx - g.size().x, header.center().y - g.size().y / 2.0), g, name_col);
        } else {
            nx = hp.text(pos2(nx, header.center().y), Align2::LEFT_CENTER, name, look::regular(11.0), name_col).max.x;
        }
        // (an audio region recorded in surround: the surround format indicator beside its name)
        if let Some(sf) = crate::envsur_facts::region_surround(region, app.sur.format) {
            crate::envsur_facts::paint_region_indicator(&hp, nx + 4.0, header.center().y, sf, name_col, header.max.x);
        }
        if alias && r.height() > 40.0 && region.name != region.ext.parent_name && !region.ext.parent_name.is_empty() {
            p.with_clip_rect(r).text(pos2(header.min.x + 5.0, header.max.y + 7.0), Align2::LEFT_CENTER, &region.ext.parent_name, look::regular(9.5), Color32::from_rgb(0xf2, 0xf2, 0xf4).gamma_multiply(0.7));
        }
    }
    let inner = Rect::from_min_max(pos2(r.min.x + 2.0, header.max.y + 2.0), pos2(r.max.x - 2.0, r.max.y - 3.0));
    let ink = light;
    if let Some(a) = &region.audio {
        // the waveform: from the file at the region's offset, at the timeline's scale (trimming
        // shows or hides audio, never squeezes it: regiontrim.rs)
        let clip = p.clip_rect().intersect(inner);
        if crate::regiontrim::draw_wave(app, p, r, inner, clip, at.0, at.1, ink) {
            return;
        }
        // else the engine's render of the region (reversed, or the file not decoded)
        let samples = app.track_audio_clip(at.0, region.start);
        let mid = inner.center().y;
        match samples {
            Some(s) if !s.is_empty() => {
                // (Bramble's smoother waveforms: multi-resolution overviews, wavecache.rs)
                // (Waveform Vertical Zoom: taller than the region, cut at its edges); the render
                // at its own length (seconds), not stretched over the region
                let secs = (s.len() / 2) as f64 / crate::audio::rate() as f64;
                let t0 = app.seconds_at(region.start as f64);
                let end = crate::smarttempo::tick_at(app, t0 + secs) as f32;
                let w = r.width() * (end - region.start as f32) / region.length.max(1) as f32;
                let zr = Rect::from_center_size(inner.center(), vec2(inner.width(), inner.height() * app.keyx.wave_zoom));
                let zr = Rect::from_min_max(pos2(r.min.x + 2.0, zr.min.y), pos2(r.min.x + w - 2.0, zr.max.y));
                crate::wavecache::draw(&p.with_clip_rect(clip), zr, clip, &s, ink);
            }
            _ => {
                p.hline(inner.x_range(), mid, Stroke::new(1.0, ink));
                let _ = a;
            }
        }
        return;
    }
    if region.notes.is_empty() {
        return;
    }
    let lo = region.notes.iter().map(|n| n.pitch).min().unwrap_or(60) as f32;
    let hi = region.notes.iter().map(|n| n.pitch).max().unwrap_or(72) as f32;
    let span = (hi - lo).max(12.0);
    let bar_t = app.bar_ticks() as f32;
    for n in &region.notes {
        // (notes outside the region, trimmed off its edges, are kept but hidden: Logic)
        if n.pos < region.start || n.pos >= region.start + region.length {
            continue;
        }
        let x0 = r.min.x + (n.pos.saturating_sub(region.start)) as f32 / bar_t * app.bar_w;
        let x1 = x0 + (n.len as f32 / bar_t * app.bar_w).max(1.5);
        if x0 > r.max.x {
            continue;
        }
        let y = inner.max.y - (n.pitch as f32 - lo) / span * (inner.height() - 2.0) - 1.0;
        p.line_segment([pos2(x0, y), pos2(x1.min(r.max.x - 1.0), y)], Stroke::new(2.0, ink));
    }
}

/// The large track icons (wide headers, as Logic's pictures): the instrument's icon big in the
/// track's colour, unframed.
fn track_icon_large(p: &egui::Painter, r: Rect, t: &lg_core::Track) {
    let c = look::region_color(t.kind);
    // (Logic's large icons are pictures with no frame, RESIZING.txt; no box here either, the
    // glyph filling the icon's square)
    crate::glyphs::paint(p, r, crate::glyphs::TrackIcon::of(t).glyph(), r.width(), icon_ink(c));
}

/// A track's icon: what it plays (keys, drums, guitar, synth, a microphone or a waveform for
/// audio) in the track's colour.
fn track_icon(p: &egui::Painter, r: Rect, t: &lg_core::Track) {
    let c = look::region_color(t.kind);
    crate::glyphs::paint(p, r, crate::glyphs::TrackIcon::of(t).glyph(), 27.0, icon_ink(c));
}

/// The icon in the track's colour, a shade darker on the light theme (to stand out on its card).
fn icon_ink(c: Color32) -> Color32 {
    if kn_ui::theme::is_light() { look::mix(c, Color32::BLACK, 0.3) } else { look::icon_color(c) }
}

pub fn ellipsize(s: &str, n: usize) -> String {
    if s.chars().count() <= n { s.to_string() } else { format!("{}…", s.chars().take(n - 1).collect::<String>()) }
}

/// Logic's fader law (roughly): -inf..+6 dB over 0..1, 0 dB at about 0.73.
pub fn db_to_frac(db: f32) -> f32 {
    if db <= -60.0 { 0.0 } else { ((db + 60.0) / 66.0).powf(1.6).clamp(0.0, 1.0) }
}

pub fn frac_to_db(f: f32) -> f32 {
    if f <= 0.001 { -96.0 } else { f.powf(1.0 / 1.6) * 66.0 - 60.0 }
}

/// A click on a region with a tool other than the Pointer (Logic's Tracks-area tools). Returns
/// true when the tool used the click.
/// Where the Scissors cut: the click snapped as the Snap setting says at the zoom (Shift: free).
pub fn scissors_at(app: &App, tick: u32, free: bool) -> u32 {
    if free { tick } else { crate::arranging::snap_tick(app, tick as f32, crate::snapzoom::px_per_tick(app) as f32).round() as u32 }
}

/// The Scissors on a region: a click on one of several selected regions cuts them all at that
/// position; on another region, that one alone.
pub fn scissors_select(app: &mut App, t: usize, r: usize) {
    if !app.region_selection().contains(&(t, r)) {
        app.selected_regions = vec![(t, r)];
    }
    app.selected_region = Some((t, r));
}

fn region_tool(app: &mut App, ui: &egui::Ui, tool: Tool, t: usize, r: usize, tick: Option<u32>, pp: Option<egui::Pos2>) -> bool {
    let bar = app.bar_ticks();
    let beat = bar / app.project.as_ref().map_or(4, |p| p.signature.0.max(1) as u32);
    let div = (beat / 4).max(1);
    match tool {
        Tool::Eraser => {
            app.selected_region = Some((t, r));
            app.selected_regions = vec![(t, r)];
            app.delete_selection();
        }
        Tool::Scissors => {
            let Some(tick) = tick else { return true };
            // (snapped as the Snap setting says at this zoom; Shift: free; Option: cuts it into
            // equal pieces of that length)
            let cut = scissors_at(app, tick, ui.input(|i| i.modifiers.shift));
            // a take folder: it and all its takes are cut (takeedit.rs)
            if crate::takeedit::scissors(app, t, r, cut) {
                return true;
            }
            scissors_select(app, t, r);
            if ui.input(|i| i.modifiers.alt) {
                if let Some(rg) = app.project.as_ref().and_then(|p| p.tracks.get(t)?.regions.get(r)) {
                    let step = cut.saturating_sub(rg.start).max(div);
                    let cuts: Vec<u32> = (1..).map(|k| rg.start + k * step).take_while(|c| *c < rg.start + rg.length).collect();
                    app.split_at(&cuts);
                }
            } else {
                app.split_at(&[cut]);
            }
        }
        Tool::Glue => {
            // a looped region: a click shortens the loop, Option-click merges it into one region
            if crate::settings11::join_looped(app, t, r, tick, ui.input(|i| i.modifiers.alt)) {
                return true;
            }
            let mut v = app.region_selection();
            if !v.contains(&(t, r)) {
                v.push((t, r));
            }
            app.selected_regions = v;
            let ctx = ui.ctx().clone();
            app.edit_command(&ctx, "Join Regions/Notes");
        }
        Tool::Mute => {
            app.checkpoint("Mute Region");
            if let Some(rg) = app.project.as_mut().and_then(|p| p.tracks.get_mut(t)?.regions.get_mut(r)) {
                rg.muted = !rg.muted;
            }
            app.after_edit();
        }
        Tool::Solo => {
            // played while held (regsolo.rs, on the press)
        }
        Tool::Zoom => {
            if let Some(pp) = pp {
                let f = if ui.input(|i| i.modifiers.alt) { 0.5 } else { 2.0 };
                let lanes_x = pp.x - (tick.unwrap_or(0) as f32 / bar as f32 - app.scroll_x) * app.bar_w;
                zoom_at(app, f, pp.x, lanes_x);
            }
        }
        Tool::Gain => return crate::regionparams::gain_click(app, ui, t, r),
        Tool::Text => {
            let cur = app.project.as_ref().map(|p| p.tracks[t].regions[r].name.clone()).unwrap_or_default();
            app.renaming_region = Some((t, r, cur));
        }
        _ => return false,
    }
    true
}

/// The T menu at the pointer: the tools with their letters (Logic's Tool Menu).
fn tool_menu(app: &mut App, ui: &mut egui::Ui) {
    let at_id = egui::Id::unique("tool-menu-at");
    if !app.tool_menu_open {
        ui.data_mut(|d| d.remove::<egui::Pos2>(at_id));
        return;
    }
    // (where the pointer was when it opened: the menu stays there, as Logic's; it followed the
    // pointer before, issue 5)
    let at = ui.data_mut(|d| *d.get_temp_mut_or_insert_with(at_id, || app.pointer));
    let roll = app.bottom == crate::app::Bottom::PianoRoll && app.editor_rect.contains(at);
    let tools: &[Tool] = if roll { &Tool::PIANO_ROLL } else { &Tool::TRACKS };
    let cur = if roll { app.roll_tool } else { app.tool };
    // (the Pointer tool, first, under the pointer)
    let area = egui::Area::new(egui::Id::unique("tool-menu")).fixed_pos(at - vec2(24.0, 14.0)).order(egui::Order::Foreground).show(ui.ctx(), |ui| {
        egui::Frame::popup(ui.style()).show(ui, |ui| {
            if let Some(t) = crate::rolltools::menu_rows(ui, tools, cur) {
                if roll {
                    app.roll_tool = t;
                } else {
                    app.tool = t;
                }
                app.tool_menu_open = false;
            }
        });
    });
    if ui.input(|i| i.pointer.any_pressed()) && !ui.input(|i| i.pointer.interact_pos()).is_some_and(|p| area.response.rect.contains(p)) {
        app.tool_menu_open = false;
    }
    // (a tool's key picks it while the menu is open: App::keys, from the Key event. Not from
    // the typed text here: the T that opened the menu types a "t" in the same frame, which
    // picked the Pointer and closed the menu at once; issue 5)
}

/// Logic's global tracks: Marker (markers as tabs; double-click the lane: a marker there; drag
/// one to move it), Tempo (the tempo as a line; drag up or down), Signature (time and key).
fn global_tracks(app: &mut App, ui: &mut egui::Ui, area: Rect, lanes_x: f32) {
    let (scroll, bw) = (app.scroll_x, app.bar_w);
    global_tracks_mapped(app, ui, area, lanes_x, scroll, bw, true);
}

/// The global tracks of the window whose configuration is current, over a time axis starting
/// at `lanes_x` with bar `scroll` there and `bw` points a bar (the Piano Roll's editor strip
/// passes its own; `tracks_area` adds the Transposition lane).
pub(crate) fn global_tracks_mapped(app: &mut App, ui: &mut egui::Ui, area: Rect, lanes_x: f32, scroll: f32, bw: f32, tracks_area: bool) {
    let p = ui.painter_at(area);
    p.rect_filled(area, 0.0, look::ta_header());
    // the headers' right-click menu: which global tracks show (Studio adds Transposition)
    let heads = Rect::from_min_max(area.min, pos2(lanes_x, area.max.y));
    let hresp = ui.interact(heads, ui.scope_id().with("global-heads"), Sense::click());
    crate::globals::header_menu(app, &hresp);
    if tracks_area && app.ta.show_transposition && !app.gt.single {
        let tr = Rect::from_min_max(pos2(area.min.x, area.max.y - TRANSPOSITION_H), area.max);
        crate::trackarea::transposition_lane(app, ui, tr, lanes_x);
    }
    let bar_t = app.bar_ticks() as f32;
    let x_of = |tick: f32| lanes_x + (tick / bar_t - scroll) * bw;
    let tick_of = |x: f32| ((x - lanes_x) / bw + scroll) * bar_t;
    let mut top = area.min.y;
    // (the global tracks shown, in their order: globals.rs)
    let placed: Vec<(usize, Rect)> = crate::globals::rows(app)
        .into_iter()
        .map(|(k, h)| {
            let r = Rect::from_min_size(pos2(area.min.x, top), vec2(area.width(), h));
            top += h;
            (k, r)
        })
        .collect();
    for &(kind, row) in &placed {
        let n = crate::globals::KINDS[kind];
        // (Logic: grey lanes for Arrangement, Marker and Signature, near-black for Tempo and
        // Chord; the headers' grey; names in white 13.5 pt, 20 pt in)
        let split = lanes_x - LANE_INSET;
        let lane_fill = match kind {
            crate::globals::TEMPO | crate::globals::CHORD => Color32::from_gray(0x0d),
            crate::globals::ARRANGEMENT | crate::globals::MARKER | crate::globals::SIGNATURE => Color32::from_gray(0x30),
            _ => look::ta_lane(),
        };
        if !kn_ui::theme::is_light() {
            p.rect_filled(Rect::from_min_max(pos2(split, row.min.y), row.max), 0.0, lane_fill);
        }
        if matches!(kind, crate::globals::TEMPO | crate::globals::CHORD) {
            let lp = ui.painter_at(Rect::from_min_max(pos2(lanes_x, row.min.y), row.max));
            let b0 = scroll.floor() as i32;
            for b in b0..b0 + ((row.max.x - lanes_x) / bw).ceil() as i32 + 1 {
                lp.vline(x_of(b as f32 * bar_t), row.min.y..=row.max.y - 1.0, Stroke::new(1.0, look::ta_bar_line()));
            }
        }
        crate::globals::header(app, ui, kind, row, lanes_x);
        p.hline(row.min.x..=split, row.max.y - 0.5, Stroke::new(1.0, look::ta_header_sep()));
        p.hline(split..=row.max.x, row.max.y - 0.5, Stroke::new(1.0, look::ta_lane_line()));
        let hl = crate::globals::head_layout(row, lanes_x, LANE_INSET, kind != crate::globals::TEMPO, kind == crate::globals::TEMPO);
        if kind != crate::globals::MOVIE {
            let n = if kind == crate::globals::ARRANGEMENT { crate::arrmarks::header_name(app).to_string() } else { n.to_string() };
            crate::globals::paint_name(ui, hl.name, &n);
        }
        let lane = Rect::from_min_max(pos2(lanes_x, row.min.y), row.max);
        let i = match kind {
            crate::globals::ARRANGEMENT => 0,
            crate::globals::MARKER => 1,
            crate::globals::TEMPO => 2,
            crate::globals::SIGNATURE => 3,
            crate::globals::CHORD => 4,
            crate::globals::MOVIE => {
                crate::movie::track_lane(app, ui, row, lanes_x);
                continue;
            }
            _ => {
                crate::beatmapping::header(app, ui, row, lanes_x);
                crate::beatmapping::lane(app, ui, lane, &x_of, &tick_of);
                continue;
            }
        };
        // (+) at the right of the Arrangement, Marker, Signature and Chord headers
        let plus = hl.plus;
        let presp = ui.interact(plus, ui.scope_id().with(("gplus", i)), Sense::click()).on_hover_text(format!("Add to the {n} track"));
        if i != 2 {
            crate::glyphs::paint(&p, plus, crate::glyphs::ph_fill::PLUS_CIRCLE, 19.0, if presp.hovered() { Color32::WHITE } else { look::text() });
        }
        let i = match i {
            0 => {
                // Arrangement: each (+) appends an 8-bar section after the last (Logic)
                if presp.clicked() {
                    let start = app.arrangement.last().map_or(0, |a| a.0 + a.1);
                    let name = SECTIONS[app.arrangement.len() % SECTIONS.len()].to_string();
                    app.arrangement.push((start, 8 * bar_t as u32, name));
                    app.dirty = true;
                }
                crate::arrmarks::lane(app, ui, Rect::from_min_max(row.min, pos2(lanes_x, row.max.y)), row, lane, &x_of, &tick_of);
                continue;
            }
            1 => {
                if presp.clicked() {
                    crate::markers::add_button(app);
                }
                0
            }
            2 => {
                // the scale: the range's ends and middle
                crate::arranging::tempo_scale(app, ui, &ui.painter_at(row), row, lanes_x, hl.scale.max.x);
                1
            }
            3 => 2,
            _ => {
                // the Chord track (chordtrk.rs)
                crate::chordtrk::lane(app, ui, row, lane, &x_of, &tick_of, presp.clicked());
                continue;
            }
        };
        let row = Rect::from_min_max(row.min, pos2(row.max.x, row.max.y));
        let _ = GLOBAL_ROW;
        match i {
            0 => crate::markers::lane(app, ui, Rect::from_min_max(row.min, pos2(lanes_x, row.max.y)), row, lane, &x_of, &tick_of),
            1 => {
                crate::globalclip::lane_focus(app, ui, lane, crate::globalclip::Focus::Tempo, &tick_of);
                crate::arranging::tempo_lane(app, ui, row, lane, &x_of, &tick_of)
            }
            _ => {
                crate::globalclip::lane_focus(app, ui, lane, crate::globalclip::Focus::Signature, &tick_of);
                crate::arranging::signature_lane(app, ui, row, lane, &x_of, &tick_of)
            }
        }
    }
    crate::globals::after_rows(app, ui, &placed, lanes_x);
}

#[cfg(test)]
mod tests {
    #[test]
    fn playhead_head_matches_logic() {
        let pts = super::playhead_head(100.0, 0.0);
        let (minx, maxx) = pts.iter().fold((f32::MAX, f32::MIN), |a, p| (a.0.min(p.x), a.1.max(p.x)));
        let maxy = pts.iter().fold(0.0f32, |a, p| a.max(p.y));
        assert_eq!((maxx - minx, maxy), (15.0, 17.0));
    }

    #[test]
    fn shift_pencil_adds_an_audio_file_region_where_clicked() {
        let mut app = crate::tm::test_app();
        let t = app.project.as_ref().unwrap().tracks.iter().position(|t| t.kind == TrackKind::Audio).unwrap_or_else(|| {
            let p = app.project.as_mut().unwrap();
            p.tracks.push(lg_core::Track::new("Audio", TrackKind::Audio));
            app.programs.push(0);
            p.tracks.len() - 1
        });
        let dir = std::env::temp_dir().join(format!("lg-pencil-audio-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let f = dir.join("clap.wav");
        // (at the engine rate: no converted copy is written)
        lg_audio::AudioFile::new(crate::audio::rate() as u32, 1, vec![0.25; 4410]).write(&f).unwrap();
        let n = app.project.as_ref().unwrap().tracks[t].regions.len();
        super::pencil_audio(&mut app, t, 3840 * 2, &f);
        let tr = &app.project.as_ref().unwrap().tracks[t];
        assert_eq!(tr.regions.len(), n + 1);
        assert_eq!(tr.regions[n].start, 3840 * 2);
        assert!(tr.regions[n].audio.is_some());
        let _ = std::fs::remove_dir_all(&dir);
    }

    use super::*;

    #[test]
    fn scissors_follow_the_snap_setting() {
        let mut app = crate::tm::test_app();
        app.snap_on = true;
        app.arr.snap = lg_core::regions::SnapMode::Bar;
        let bar = app.bar_ticks();
        assert_eq!(scissors_at(&app, bar + 100, false), bar);
        assert_eq!(scissors_at(&app, bar + 100, true), bar + 100, "Shift: free");
        app.arr.snap = lg_core::regions::SnapMode::Beat;
        let beat = bar / 4;
        assert_eq!(scissors_at(&app, beat + 100, false), beat);
    }

    #[test]
    fn scissors_keep_a_selection_they_click_in() {
        let mut app = crate::tm::test_app();
        app.selected_regions = vec![(0, 0), (1, 0)];
        scissors_select(&mut app, 1, 0);
        assert_eq!(app.selected_regions, vec![(0, 0), (1, 0)]);
        scissors_select(&mut app, 2, 0);
        assert_eq!(app.selected_regions, vec![(2, 0)]);
    }
}

/// The Tracks area's vertical zoom after an Option-scroll of `dy` points (0 = 1; Studio's 0.85-4 range).
pub fn v_zoom_scrolled(z: f32, dy: f32) -> f32 {
    let z = if z > 0.0 { z } else { 1.0 };
    (z * (1.0 + dy * 0.003)).clamp(0.85, 4.0)
}

/// A click on a track's header (its empty part, icon or name) selects the track as Logic's
/// does: Shift-click adds or removes it (and its marquee row), Command-click toggles it, a plain
/// click also selects its regions when Settings asks (Option-click: the track alone).
pub fn header_click(app: &mut App, ui: &egui::Ui, i: usize) {
    let (shift, cmd, alt) = ui.input(|i| (i.modifiers.shift, i.modifiers.command, i.modifiers.alt));
    if shift {
        crate::regionparams::marquee_toggle_track(app, i);
    }
    crate::trackarea::click_track(app, i, shift, cmd);
    if shift {
        // (the control bar's Solo on: Shift-click solos the tracks it selects)
        crate::buildefacts::solo_selected_tracks(app);
    }
    if shift && alt {
        crate::settings11::shift_alt_header(app, i);
    }
    if !shift && !cmd && !alt {
        crate::prefs::track_clicked(app, i, false);
    } else if !alt {
        // (several selected: all their regions, as one track's)
        crate::tracksel::select_regions_of_selection(app);
    }
}

/// The Pencil's Shift-click on an audio track: `file` added as a region on track `t` at `start`.
pub fn pencil_audio(app: &mut App, t: usize, start: u32, file: &std::path::Path) {
    let before = app.project.as_ref().and_then(|p| p.tracks.get(t)).map_or(0, |tr| tr.regions.len());
    app.selected_track = Some(t);
    app.import_file(file);
    let Some(tr) = app.project.as_mut().and_then(|p| p.tracks.get_mut(t)) else { return };
    if tr.regions.len() > before {
        let r = tr.regions.len() - 1;
        tr.regions[r].start = start;
        app.selected_region = Some((t, r));
        app.after_edit();
    }
}
