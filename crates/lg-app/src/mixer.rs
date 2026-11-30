//! The Mixer (X): one channel strip per track, aux, VCA and the Stereo Out, as Logic's: the
//! Setting button, the gain reduction meter, the EQ thumbnail, MIDI FX, the input / instrument
//! slot, the Audio FX (click: the plug-in's window, hover: bypass, the arrow: the plug-in menu,
//! drag: move, Option-drag: copy), the sends, the output, the group, the automation mode, the
//! pan knob, the VCA slot, volume and peak readouts, the fader with its meter, Mute / Solo and
//! the name (click: select, Shift / ⌘-click: add). Faders drag (Option-click / double-click:
//! 0 dB), knobs drag up and down. The bar: Edit / Options / View, Sends on Faders, the filter
//! buttons (Audio … MIDI, in All), Single | Tracks | All. Edits go on the Mixer Undo list;
//! groups follow (mixstate).

/// Low Latency Monitoring's orange text on bypassed slots.
const LL_ORANGE: Color32 = Color32::from_rgb(0xf0, 0x9a, 0x2c);

#[allow(unused_imports)]
use crate::menuscroll::{PopupFit as _, ResponseFit as _, UiFit as _};
use egui::{pos2, vec2, Align2, Color32, Rect, Sense, Stroke};
use lg_core::TrackKind;

use crate::app::{App, MixerView};
use crate::audio::{FxStrip, Out};
use crate::look;
use crate::mixstate::{self, Input, Kind, MASTER, VCA};
use crate::tracks::{db_to_frac, frac_to_db};

// (mixer-*.png @2x: 79 pt wide strips, 73 pt narrow ones)
const STRIP_W: f32 = 79.0;
const NARROW_W: f32 = 73.0;
/// Strip indexes from here up are aux strips (AUX + the aux's index).
pub const AUX: usize = 1_000_000;

pub fn fx_strip(s: usize) -> FxStrip {
    if s == MASTER {
        FxStrip::Master
    } else if s >= AUX {
        FxStrip::Aux(s - AUX)
    } else {
        FxStrip::Track(s)
    }
}

fn shown(app: &App, part: &str) -> bool {
    !app.mix.hidden_parts.contains(part)
}

const KINDS: [(Kind, &str); 8] = [(Kind::Audio, "Audio"), (Kind::Inst, "Inst"), (Kind::Aux, "Aux"), (Kind::Bus, "Bus"), (Kind::Input, "Input"), (Kind::Output, "Output"), (Kind::MasterVca, "Master/VCA"), (Kind::Midi, "MIDI")];
const VIEWS: [(MixerView, &str); 3] = [(MixerView::Single, "Single"), (MixerView::Tracks, "Tracks"), (MixerView::All, "All")];

fn sof_text(app: &App) -> String {
    match app.sends_on_faders {
        Some(b) => format!("Sends on Faders: Bus {}", b + 1),
        None => "Sends on Faders: Off".into(),
    }
}

fn sof_items(app: &mut App, ui: &mut egui::Ui) {
    if ui.add(egui::Button::selectable(app.sends_on_faders.is_none(), "Off")).clicked() {
        app.sends_on_faders = None;
        ui.close();
    }
    let mut buses: Vec<usize> = app.auxes.iter().map(|a| a.bus).collect();
    buses.sort();
    buses.dedup();
    for b in buses {
        if ui.add(egui::Button::selectable(app.sends_on_faders == Some(b), format!("Bus {}", b + 1))).clicked() {
            app.sends_on_faders = Some(b);
            ui.close();
        }
    }
}

fn toggle_kind(app: &mut App, ui: &egui::Ui, k: Kind) {
    // (Option-click: only this type; again: all of them)
    if ui.input(|i| i.modifiers.alt) {
        crate::mixext::solo_kind(app, k);
    } else {
        crate::mixercmd::toggle_kind(app, k);
    }
}

/// The Mixer bar: Edit / Options / View, then Sends on Faders, Single | Tracks | All, the
/// channel-type filters and the strip width, as many as fit (the rest in "…", Logic's order).
fn bar_controls(app: &mut App, ui: &mut egui::Ui, bar: Rect) {
    use crate::barfit::{cell, fit, more_button, text_popup, text_w, Slot, GAP, MORE_W};
    let id = ui.scope_id().with("mixer-bar");
    let cy = bar.center().y;
    let mut end = bar.min.x + 10.0;
    ui.scope_builder(egui::UiBuilder::new().max_rect(Rect::from_min_max(pos2(bar.min.x + 14.0, bar.min.y + 3.0), pos2(bar.min.x + 320.0, bar.max.y - 3.0))).layout(egui::Layout::left_to_right(egui::Align::Center)), |ui| {
        crate::menus::local_bar(app, ui, &[("Edit", "mixer-Edit"), ("Options", "mixer-Options"), ("View", "mixer-View")]);
        end = ui.min_rect().max.x - 8.0;
    });
    let sof = sof_text(app);
    // (Logic 13, mixer-bar.png @2x: … Sends on Faders, Single | Tracks | All, then the channel-type
    // filters as buttons when the bar is wide enough; at the right end the "… ⌄" menu (62 pt; the
    // filters that didn't fit, mixer-bar-menu.txt) 5 pt before the 61 × 24 pt pair of strip-width
    // buttons, 20 pt from the bar's right edge)
    let kinds_w: Vec<f32> = KINDS.iter().map(|(_, n)| text_w(ui, n) + 14.0).collect();
    let right_end = bar.max.x - 20.0;
    let pair = Rect::from_min_max(pos2(right_end - 61.0, cy - 12.0), pos2(right_end, cy + 12.0));
    let widths = [GAP + text_w(ui, &sof) + 32.0, GAP + 186.0, GAP + kinds_w.iter().sum::<f32>()];
    let room = pair.min.x - 5.0 - end;
    let shown = fit(&widths.iter().map(|&w| Slot { w, drop: 1 }).collect::<Vec<_>>(), room, MORE_W + GAP);
    let mut x = end;
    let p = ui.painter().clone();
    if shown[0] {
        let r = cell(cy, x + GAP, widths[0] - GAP);
        let resp = text_popup(ui, r, id.with("sof"), &sof, "Sends on Faders");
        egui::Popup::menu(&resp).show_fit(|ui| sof_items(app, ui));
        x += widths[0];
    }
    if shown[1] {
        let seg = cell(cy, x + GAP, 186.0);
        p.rect_filled(seg, 6.0, look::group_bg());
        for (k, (v, name)) in VIEWS.into_iter().enumerate() {
            let r = Rect::from_min_size(pos2(seg.min.x + k as f32 * 62.0, seg.min.y), vec2(62.0, seg.height()));
            let on = app.mixer_view == v;
            if on {
                p.rect_filled(r, 6.0, look::accent());
            }
            p.text(r.center(), Align2::CENTER_CENTER, name, look::regular(13.0), if on { Color32::WHITE } else { look::text() });
            if ui.interact(r, id.with(("mixview", k)), Sense::click()).clicked() {
                app.mixer_view = v;
            }
        }
        x += widths[1];
    }
    if shown[2] {
        // (one #363636 group as Single | Tracks | All, hairlines between; a shown type in the
        // text colour, a hidden one dimmed)
        let seg = cell(cy, x + GAP, widths[2] - GAP);
        p.rect_filled(seg, 6.0, look::group_bg());
        let mut kx = seg.min.x;
        for (i, (k, label)) in KINDS.into_iter().enumerate() {
            let r = Rect::from_min_size(pos2(kx, seg.min.y), vec2(kinds_w[i], seg.height()));
            if i > 0 {
                p.vline(kx, r.center().y - 7.0..=r.center().y + 7.0, Stroke::new(1.0, look::text_dim().gamma_multiply(0.55)));
            }
            kx += kinds_w[i];
            let on = !app.mix.hidden.contains(&k);
            p.text(r.center(), Align2::CENTER_CENTER, label, look::regular(13.0), if on { look::text() } else { look::text_dim().gamma_multiply(0.6) });
            if ui.interact(r, id.with(("kind", i)), Sense::click()).on_hover_text("Click: show or hide; Alt-click: only this type").clicked() {
                toggle_kind(app, ui, k);
            }
        }
    }
    // the strip-width pair: three columns = narrow strips, two = wide (the chosen one in the accent)
    for (k, (narrow, icon, tip)) in [(true, crate::glyphs::ph::COLUMNS, "Narrow Channel Strips"), (false, crate::glyphs::ph::SIDEBAR_SIMPLE, "Wide Channel Strips")].into_iter().enumerate() {
        let r = Rect::from_min_size(pos2(pair.min.x + k as f32 * 30.5, pair.min.y), vec2(30.5, 24.0));
        let on = app.mix.narrow == narrow;
        p.rect_filled(r, 6.0, if on { look::accent() } else { look::group_bg() });
        crate::glyphs::paint(&p, r, icon, 15.0, if on { Color32::WHITE } else { look::text() });
        if ui.interact(r, id.with(("width", k)), Sense::click()).on_hover_text(tip).clicked() {
            app.mix.narrow = narrow;
        }
    }
    let mr = cell(cy, pair.min.x - 5.0 - MORE_W, MORE_W);
    let resp = more_button(ui, mr, id.with("more"));
    egui::Popup::menu(&resp).show_fit(|ui| {
        ui.set_min_width(220.0);
        if !shown[0] {
            ui.menu_button_fit("Sends on Faders", |ui| sof_items(app, ui));
        }
        if !shown[1] {
            for (v, name) in VIEWS {
                if ui.add(egui::Button::selectable(app.mixer_view == v, name)).clicked() {
                    app.mixer_view = v;
                    ui.close();
                }
            }
            ui.separator();
        }
        if !shown[2] {
            for (k, label) in KINDS {
                if ui.add(egui::Button::selectable(!app.mix.hidden.contains(&k), label)).on_hover_text("Click: show or hide; Alt-click: only this type").clicked() {
                    toggle_kind(app, ui, k);
                }
            }
        }
    });
}

pub fn show(app: &mut App, ui: &mut egui::Ui, area: Rect) {
    crate::recentplug::sync(&app.logic_settings);
    let p = ui.painter_at(area);
    p.rect_filled(area, 0.0, look::pane_bg());
    p.hline(area.x_range(), area.min.y, Stroke::new(1.0, look::line()));
    let Some(proj) = app.project.clone() else { return };
    app.mix.slot_rects.clear();
    // Logic's Mixer bar: Edit / Options / View, Sends on Faders, the filters, Single | Tracks | All
    // (40 pt as Logic's local bars; laid out by its width: what doesn't fit is in "…", in the
    // order of Logic's Mixer "…" menu; barfit.rs)
    let bar = Rect::from_min_size(area.min, vec2(area.width(), 40.0));
    p.rect_filled(bar, 0.0, look::header_bg());
    p.hline(bar.x_range(), bar.max.y, Stroke::new(1.0, look::line()));
    bar_controls(app, ui, bar);
    let body = Rect::from_min_max(pos2(area.min.x, bar.max.y + 1.0), area.max);
    // which strips: Single = the selected track and what it feeds; Tracks = the tracks, the
    // auxes and VCAs in use; All = every channel strip; then the filters
    let tracks: Vec<usize> = match app.mixer_view {
        MixerView::Single => app.selected_track.into_iter().filter(|t| *t < proj.tracks.len()).collect(),
        _ => (0..proj.tracks.len()).collect(),
    };
    let feeds: Vec<usize> = tracks.iter().flat_map(|t| app.sends.get(t).into_iter().flatten().map(|s| s.bus).chain(match app.mix.outputs.get(t) { Some(Out::Bus(b)) => Some(*b), _ => None })).collect();
    let auxes: Vec<usize> = match app.mixer_view {
        MixerView::Single => (0..app.auxes.len()).filter(|a| feeds.contains(&app.auxes[*a].bus)).collect(),
        MixerView::Tracks => (0..app.auxes.len()).filter(|a| mixstate::bus_used(app, app.auxes[*a].bus)).collect(),
        MixerView::All => (0..app.auxes.len()).collect(),
    };
    let mut strips: Vec<usize> = tracks;
    strips.extend(auxes.into_iter().map(|a| AUX + a));
    if app.mixer_view != MixerView::Single {
        strips.extend((0..app.mix.vcas.len()).map(|v| VCA + v));
    }
    strips.retain(|s| !app.mix.hidden.contains(&mixstate::kind_of(app, *s)));
    // (Follow Hide, Follow Track Stacks, Channels with Sends only…: mixext.rs)
    crate::mixext::filter_strips(app, &mut strips);
    crate::multiout::order_strips(app, &mut strips);
    let w = if app.mix.narrow { NARROW_W } else { STRIP_W };
    // the strips scroll sideways (the wheel, a trackpad), the Stereo Out stays at the right
    // (and right of it the other output strips and the Master: outstrips.rs)
    let tail = crate::outstrips::tail_count(app);
    let room = body.max.x - tail as f32 * (w + 2.0) - 14.0;
    // (View ▸ Hide Legend: the label column at the left)
    let lw = if crate::mixmulti::legend_shown(app) { crate::mixmulti::LEGEND_W } else { 0.0 };
    let fits = (((room - body.min.x - 8.0 - lw) / (w + 2.0)).floor() as usize).max(1);
    // (not while a trackpad swipe moves the control under the pointer: finescroll.rs)
    if ui.rect_contains_pointer(body) && !crate::finescroll::claimed(ui.ctx()) {
        let d = ui.input(|i| i.smooth_scroll_delta);
        let dx = if d.x.abs() > d.y.abs() { d.x } else { d.y };
        if dx != 0.0 {
            app.mix.scroll -= dx / (w + 2.0);
        }
    }
    // (a Shift-clicked Output / VCA destination scrolls into view)
    if let Some(d) = app.tm.mx.scroll_to.take() {
        if let Some(k) = strips.iter().position(|x| *x == d) {
            let first = app.mix.scroll.round() as usize;
            if k < first || k >= first + fits {
                app.mix.scroll = k.saturating_sub(fits / 2) as f32;
            }
        }
    }
    app.mix.scroll = app.mix.scroll.clamp(0.0, strips.len().saturating_sub(fits) as f32);
    let skip = app.mix.scroll.round() as usize;
    let mut x = body.min.x + 8.0 + lw;
    let mut last_kind = None;
    let mut drawn: Vec<(Rect, usize)> = Vec::new();
    app.mix.multi.rows.clear();
    for &s in strips.iter().skip(skip) {
        if x + w > room {
            break;
        }
        let k = (s >= AUX) as u8 + (s >= VCA) as u8;
        if last_kind.is_some_and(|l| l != k) {
            x += 8.0;
            p.vline(x - 5.0, body.min.y + 8.0..=body.max.y - 8.0, Stroke::new(1.0, look::line()));
        }
        last_kind = Some(k);
        let r = Rect::from_min_size(pos2(x, body.min.y + 6.0), vec2(w, body.height() - 10.0));
        drawn.push((r, s));
        crate::mixmulti::LEGEND_FROM.store(drawn.len() == 1, std::sync::atomic::Ordering::Relaxed);
        if s >= VCA {
            vca_strip(app, ui, r, s - VCA);
        } else if s >= AUX {
            aux_strip(app, ui, r, s - AUX);
        } else {
            track_strip(app, ui, r, s);
        }
        x += w + 2.0;
    }
    crate::mixplus::marquee(app, ui, body, &drawn);
    if lw > 0.0 {
        crate::mixmulti::draw_legend(app, ui, body);
    }
    // the Click channel strip: right of the instrument strips, in the All view only (clickstrip.rs)
    if crate::clickstrip::shown(app.mixer_view) && x + 8.0 + w <= room && strips.len() <= skip + fits {
        p.vline(x + 3.0, body.min.y + 8.0..=body.max.y - 8.0, Stroke::new(1.0, look::line()));
        crate::clickstrip::strip(app, ui, Rect::from_min_size(pos2(x + 8.0, body.min.y + 6.0), vec2(w, body.height() - 10.0)));
        x += w + 10.0;
    }
    // the Stereo Out at the right
    let r = Rect::from_min_size(pos2(body.max.x - tail as f32 * (w + 2.0) - 6.0, body.min.y + 6.0), vec2(w, body.height() - 10.0));
    if r.min.x > x - 2.0 && !app.mix.hidden.contains(&Kind::MasterVca) {
        output_strip(app, ui, r);
        crate::outstrips::draw_tail(app, ui, r.translate(vec2(w + 2.0, 0.0)), w + 2.0);
    }
    crate::mixmulti::prompt_ui(app, ui.ctx());
    // a plug-in slot dropped: moved there, or copied with Option (Logic's Option-drag)
    if let Some((from, k)) = app.mix.slot_drag {
        if let Some(pp) = ui.ctx().pointer_latest_pos() {
            ui.painter().text(pp + vec2(10.0, 0.0), Align2::LEFT_CENTER, mixstate::inserts(app, from).get(k).map(|u| u.name.clone()).unwrap_or_default(), look::regular(11.0), look::text());
            // the drop position: a coloured line at the top of the slot it would go into
            if let Some(r) = drop_line(&app.mix.slot_rects, pp) {
                ui.painter().hline(r.x_range(), r.min.y, Stroke::new(2.0, look::accent()));
            }
        }
        if ui.input(|i| i.pointer.any_released()) {
            let copy = ui.input(|i| i.modifiers.alt);
            let at = ui.ctx().pointer_latest_pos().and_then(|pp| app.mix.slot_rects.iter().find(|(r, ..)| r.contains(pp)).map(|(_, s, k)| (*s, *k)));
            app.mix.slot_drag = None;
            if let Some((to, tk)) = at {
                move_plugin(app, from, k, to, tk, copy);
            }
        }
    }
}

/// The slot a dragged plug-in would drop into (its top edge gets the drop line).
/// The shortest fader block a strip keeps (Logic, mixer-*.png: 0 to 60 dB in 134 pt at every pane height); a
/// shorter Mixer pane clips the strip from the top instead.
/// The Mixer pane's height in Logic (mixer-README.txt, bar included): minimum, default, maximum.
pub const PANE_MIN: f32 = 155.0;
pub const PANE_DEFAULT: f32 = 458.0;
pub const PANE_MAX: f32 = 725.0;

/// How far a strip with `top_h` points of rows above its fader is pushed up (clipped) in a strip
/// `visible_h` tall: just enough to keep the fader block MIN_FADER_H tall; continuous and
/// monotonic in the height.
pub fn clip_amount(top_h: f32, visible_h: f32) -> f32 {
    (top_h + MIN_FADER_H + BOTTOM_ROOM - visible_h).max(0.0)
}

/// The rows under the fader: Mute/Solo and the name.
pub const BOTTOM_ROOM: f32 = 62.0;

pub const MIN_FADER_H: f32 = 134.0;

/// The dB scale's marks for a fader `fh` tall ending at `bottom`: Logic's 0 3 6 … 60, leaving out
/// any label closer than 8.5 pt to the one above it.
pub fn scale_marks(fh: f32, bottom: f32) -> Vec<(f32, f32)> {
    let mut out: Vec<(f32, f32)> = Vec::new();
    for db in [0.0f32, 3.0, 6.0, 9.0, 12.0, 15.0, 18.0, 21.0, 24.0, 30.0, 35.0, 40.0, 45.0, 50.0, 60.0] {
        let yy = bottom - db_to_frac(-db) * fh;
        if out.last().is_none_or(|&(_, py)| yy - py >= 8.5) {
            out.push((db, yy));
        }
    }
    out
}

pub fn drop_line(slots: &[(Rect, usize, usize)], pp: egui::Pos2) -> Option<Rect> {
    slots.iter().find(|(r, ..)| r.contains(pp)).map(|(r, ..)| *r)
}

/// Moves (or copies) insert `k` of strip `from` to insert place `tk` of strip `to`.
pub fn move_plugin(app: &mut App, from: usize, k: usize, to: usize, tk: usize, copy: bool) {
    let Some(u) = mixstate::inserts(app, from).get(k).cloned() else { return };
    if from == to && !copy && (tk == k || tk == k + 1) {
        return;
    }
    mixstate::checkpoint(app, if copy { "Copy Plug-in" } else { "Move Plug-in" });
    let mut tk = tk;
    if !copy {
        mixstate::edit_inserts(app, from, |v| {
            v.remove(k);
        });
        if from == to && tk > k {
            tk -= 1;
        }
    }
    mixstate::edit_inserts(app, to, |v| {
        let at = tk.min(v.len());
        v.insert(at, u);
    });
    app.load_engine();
}

/// An aux strip (its bus in, its effects, its fader).
pub fn aux_strip(app: &mut App, ui: &mut egui::Ui, r: Rect, a: usize) {
    let Some(aux) = app.auxes.get(a).cloned() else { return };
    let meter = app.engine.lock().map(|e| e.aux_meters.get(a).copied().unwrap_or(0.0)).unwrap_or(0.0);
    let sel = app.mix.selected.contains(&(AUX + a));
    if let Some(v) = strip(app, ui, r, AUX + a, &aux.name, None, (aux.volume_db, aux.pan, aux.mute, aux.solo), meter, sel) {
        let old = (aux.volume_db, aux.pan, aux.mute, aux.solo);
        mixstate::set_values(app, AUX + a, v);
        mixstate::follow_group(app, AUX + a, old, v);
        app.dirty = true;
        app.load_engine();
    }
}

/// A VCA fader strip.
pub fn vca_strip(app: &mut App, ui: &mut egui::Ui, r: Rect, v: usize) {
    let Some(x) = app.mix.vcas.get(v).cloned() else { return };
    let sel = app.mix.selected.contains(&(VCA + v));
    if let Some(nv) = strip(app, ui, r, VCA + v, &x.name, None, (x.volume_db, 0.0, x.mute, x.solo), 0.0, sel) {
        mixstate::set_values(app, VCA + v, nv);
        app.dirty = true;
        app.load_engine();
    }
}

/// A track's channel strip (the Mixer's, and the Inspector's left one).
pub fn track_strip(app: &mut App, ui: &mut egui::Ui, r: Rect, i: usize) {
    let Some(t) = app.project.as_ref().and_then(|p| p.tracks.get(i)).cloned() else { return };
    // (an External MIDI track: a MIDI channel strip)
    if t.extra.set.external.is_some() && !crate::utilwin::ext_instrument(app, i) {
        crate::mixwin::midi_strip(app, ui, r, i);
        return;
    }
    let meter = app.engine.lock().map(|e| e.meters.get(i).copied().unwrap_or(0.0)).unwrap_or(0.0);
    let sel = app.selected_track == Some(i) || app.mix.selected.contains(&i);
    // Sends on Faders: the fader is the send's level to that bus
    if let Some(b) = app.sends_on_faders {
        let k = app.sends.get(&i).and_then(|v| v.iter().position(|s| s.bus == b));
        let level = k.and_then(|k| app.sends.get(&i).map(|v| v[k].level_db)).unwrap_or(-90.0);
        if let Some((v, ..)) = strip(app, ui, r, i, &t.name, Some(t.kind), (level, t.pan, t.mute, t.solo), meter, sel) {
            if let Some(k) = k {
                if let Some(x) = app.sends.get_mut(&i).and_then(|l| l.get_mut(k)) {
                    x.level_db = v;
                }
                app.dirty = true;
                app.load_engine();
            }
        }
        return;
    }
    // control surface bars: a bar in the surface's colour on the strips it controls
    if crate::mixext::comp(app, "Control Surface Bars") {
        if let Some(c) = crate::surfaces::controlled_tracks(app).get(&i) {
            let c = Color32::from_rgb((c >> 16) as u8, (c >> 8) as u8, *c as u8);
            ui.painter().rect_filled(Rect::from_min_size(pos2(r.min.x + 2.0, r.max.y - 4.0), vec2(r.width() - 4.0, 3.0)), 1.0, c);
        }
    }
    if let Some((v, pan, m, s)) = strip(app, ui, r, i, &t.name, Some(t.kind), (t.volume_db, t.pan, t.mute, t.solo), meter, sel) {
        let old = (t.volume_db, t.pan, t.mute, t.solo);
        mixstate::set_values(app, i, (v, pan, m, s));
        mixstate::follow_group(app, i, old, (v, pan, m, s));
        if v != t.volume_db {
            crate::automation::record(app, i, crate::automation::VOLUME, crate::automation::db_to_logic(v));
        }
        if pan != t.pan {
            crate::automation::record(app, i, crate::automation::PAN, 64.0 + pan * 63.0);
        }
        app.dirty = true;
        app.sync_mix();
    }
}

/// The Stereo Out strip (the master level and the master chain).
pub fn output_strip(app: &mut App, ui: &mut egui::Ui, r: Rect) {
    let master = app.engine.lock().map(|e| e.surround.as_ref().map_or(e.master_meter, |s| s.meters.iter().copied().fold(0.0, f32::max))).unwrap_or(0.0);
    // (a surround project: the surround master channel strip, its fader the master level;
    // otherwise the Stereo Out's own fader: the Master strip beside it scales every output)
    let sur = crate::surround::active(app);
    let master_db = if sur { 20.0 * app.engine.lock().map(|e| e.master).unwrap_or(1.0).max(1e-5).log10() } else { crate::outstrips::stereo_db(app) };
    let name = if sur { "Surround" } else { "Stereo Out" };
    if let Some((v, ..)) = strip(app, ui, r, MASTER, name, None, (master_db, 0.0, false, false), master, app.mix.selected.contains(&MASTER)) {
        if sur {
            if let Ok(mut e) = app.engine.lock() {
                e.master = crate::app::db_to_gain(v);
            }
        } else {
            crate::outstrips::set_stereo_db(app, v);
        }
    }
    if crate::surround::active(app) {
        crate::surround_ui::bounce_button(app, ui, r);
    }
}

fn effect_names() -> &'static std::collections::HashSet<&'static str> {
    static S: std::sync::OnceLock<std::collections::HashSet<&'static str>> = std::sync::OnceLock::new();
    S.get_or_init(|| crate::units::effect_names().into_iter().collect())
}

/// False for the Ducker on a strip that is neither an output nor an aux.
pub fn insertable_on(plugin: &str, output_or_aux: bool) -> bool {
    output_or_aux || lg_fx::logic_name(plugin) != "Ducker"
}

#[cfg(test)]
mod ducker_tests {
    #[test]
    fn ducker_only_on_output_and_aux() {
        assert!(!super::insertable_on("Ducker", false));
        assert!(super::insertable_on("Ducker", true));
        assert!(super::insertable_on("Compressor", false));
    }
}

/// Logic's plug-in menu (data/context-menus.txt mixer-audiofx-slot): the categories and
/// plug-ins, each with Stereo / Dual Mono; the ones Studio has are enabled. Returns the pick
/// (Some(None): No Plug-in).
fn plugin_menu(ui: &mut egui::Ui, current: Option<&str>, ducker_ok: bool, mono_strip: bool, output_strip: bool, fmt: Option<lg_fx::plugfmt::Ctx>) -> Option<Option<String>> {
    let mut picked = None;
    ui.set_min_width(200.0);
    // (the search field at the menu's top: mixext.rs)
    if let Some(n) = crate::mixext::plugin_search(ui) {
        picked = Some(Some(n));
    }
    if current.is_some() && ui.button("No Plug-in").clicked() {
        picked = Some(None);
        ui.close();
    }
    // (Show recent plug-in list in plug-in menu: the last picks first)
    if let Some(n) = crate::recentplug::menu_items(ui, false) {
        picked = Some(Some(n));
    }
    fn walk(ui: &mut egui::Ui, items: &[crate::menus::Item], current: Option<&str>, picked: &mut Option<Option<String>>, mono: bool, output: bool, fmt: Option<lg_fx::plugfmt::Ctx>) {
        for it in items {
            if it.separator {
                ui.separator();
                continue;
            }
            if it.label == "Audio Units" {
                // the Plug-in Manager's categories (hosted plug-ins beside the built-in ones)
                if let Some(n) = crate::hosting::category_menus(ui, lg_host::Kind::Effect, current) {
                    *picked = Some(Some(n));
                }
                // the hosted CLAP / VST3 / LV2 effects, by manufacturer (hosting.rs)
                ui.menu_button_fit("Audio Units", |ui| {
                    if let Some(n) = crate::hosting::menu_items(ui, lg_host::Kind::Effect, current) {
                        *picked = Some(Some(n));
                    }
                });
                continue;
            }
            let have = effect_names().contains(it.label.as_str());
            let is_plugin = it.children.iter().any(|c| c.label == "Stereo" || c.label == "Dual Mono" || c.label == "Mono");
            if is_plugin {
                let label = if current == Some(it.label.as_str()) { format!("✓ {}", lg_fx::shown(&it.label)) } else { lg_fx::shown(&it.label).to_string() };
                ui.add_enabled_ui(have, |ui| {
                    // (a track or aux strip: the plug-in formats for the strip's format at this
                    // slot; choosing the name itself inserts the default: stripfmt.rs)
                    if let Some(c) = fmt {
                        let c = crate::stripfmt::for_plugin(&c, &it.label);
                        let r = ui.menu_button_fit(label.clone(), |ui| crate::stripfmt::submenu(ui, &c, &it.label, picked));
                        if r.response.clicked() && picked.is_none() {
                            *picked = Some(Some(it.label.clone()));
                            ui.close();
                        }
                        return;
                    }
                    ui.menu_button_fit(label, |ui| {
                        // (Gain comes in Mono, Mono -> Stereo and Stereo versions: the strip's
                        // format picks which one the window shows)
                        // (an output strip's inserts need no mono-to-stereo conversion)
                        let versions: Vec<(&str, bool)> = if it.label == "Gain" { crate::mixmulti::gain_versions(mono, output) } else { vec![("Stereo", true)] };
                        for (v, on) in &versions {
                            if ui.add_enabled(*on, egui::Button::new(*v)).clicked() {
                                *picked = Some(Some(it.label.clone()));
                                ui.close();
                            }
                        }
                        ui.add_enabled(false, egui::Button::new("Dual Mono"));
                    });
                });
            } else if !it.children.is_empty() {
                ui.menu_button_fit(&it.label, |ui| walk(ui, &it.children, current, picked, mono, output, fmt));
            } else {
                ui.add_enabled(false, egui::Button::new(lg_fx::shown(&it.label)));
            }
        }
    }
    walk(ui, crate::menus::context("mixer-audiofx-slot"), current, &mut picked, mono_strip, output_strip, fmt);
    // Option-click: the Legacy submenu (Logic's older plug-ins: legacy.rs in lg-fx)
    if ui.input(|i| i.modifiers.alt) || ui.data(|d| d.get_temp::<bool>(egui::Id::unique("fx-menu-legacy"))).unwrap_or(false) {
        ui.data_mut(|d| d.insert_temp(egui::Id::unique("fx-menu-legacy"), true));
        ui.separator();
        ui.menu_button_fit("Legacy", |ui| {
            for n in lg_fx::legacy::NAMES {
                // (the Ducker goes only on output and aux channel strips)
                if *n == "Ducker" && !ducker_ok {
                    ui.add_enabled(false, egui::Button::new(*n)).on_disabled_hover_text("The Ducker can only be inserted on output and aux channel strips");
                    continue;
                }
                if ui.add(egui::Button::selectable(current == Some(*n), *n)).clicked() {
                    picked = Some(Some(n.to_string()));
                    ui.close();
                }
            }
        });
    }
    if picked.is_some() {
        ui.data_mut(|d| d.remove::<bool>(egui::Id::unique("fx-menu-legacy")));
    }
    if matches!(&picked, Some(Some(n)) if !insertable_on(n, ducker_ok)) {
        picked = None;
    }
    if let Some(Some(n)) = &picked {
        crate::recentplug::used(false, n);
    }
    picked
}

fn bus_menu(ui: &mut egui::Ui, app: &App, current: Option<usize>) -> Option<usize> {
    // (with a search field, I/O labels and the aux strips' names: mixext.rs)
    crate::mixext::bus_menu(ui, app, current)
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn strip(app: &mut App, ui: &mut egui::Ui, r: Rect, i: usize, name: &str, kind: Option<TrackKind>, vals: (f32, f32, bool, bool), meter: f32, selected: bool) -> Option<(f32, f32, bool, bool)> {
    // laid out in a rect as tall as it needs (`deficit` above the visible one), clipped to what shows
    let visible = r;
    let deficit_id = ui.scope_id().with(("strip-deficit", i));
    // (deterministic in the pane height: the strip's rows above the fader don't depend on it, so
    // their height, measured once, gives the clipped amount in the same frame; no feedback, no jumps)
    let top_h: f32 = ui.ctx().data(|d| d.get_temp(deficit_id)).unwrap_or(0.0);
    let deficit = clip_amount(top_h, r.height());
    let r = Rect::from_min_max(pos2(r.min.x, r.min.y - deficit), r.max);
    let ui = &mut ui.new_child(egui::UiBuilder::new().max_rect(visible).id_salt(("strip-clip", i)));
    ui.set_clip_rect(visible.intersect(ui.clip_rect()));
    let p = ui.painter_at(visible);
    p.rect_filled(r, 6.0, if selected { look::track_selected() } else { look::header_bg() });
    crate::mixext::strip_bg(app, ui, r, i);
    let mut out = None;
    let (mut vol, mut pan, mut mute, mut solo) = vals;
    let is_vca = i >= VCA && i != MASTER;
    let is_master = i == MASTER;
    let aux = (i >= AUX && !is_vca && !is_master).then(|| i - AUX);
    let is_track = i < AUX;
    let id = ui.scope_id().with(("strip", i));
    let slot = |p: &egui::Painter, y: f32, text: &str, fill: Option<Color32>| {
        let s = Rect::from_min_size(pos2(r.min.x + 8.0, y), vec2(r.width() - 16.0, 20.0));
        p.rect_filled(s, 4.0, fill.unwrap_or(look::group_bg()));
        p.with_clip_rect(s.shrink(2.0)).text(s.center(), Align2::CENTER_CENTER, text, look::regular(11.0), if fill.is_some() { Color32::WHITE } else { look::text_dim() });
    };
    let slot_rect = |y: f32| Rect::from_min_size(pos2(r.min.x + 8.0, y), vec2(r.width() - 16.0, 20.0));
    let mut y = r.min.y + 8.0;
    y = crate::mixext::top_rows(app, ui, &p, r, y, i);
    // Setting: the channel strip setting menu
    if shown(app, "Setting Menu") {
        crate::mixmulti::row(app, "Setting", y);
        slot(&p, y, "Setting", None);
        if is_track {
            crate::brfocus::triangle(app, ui, slot_rect(y), i, crate::brfocus::Target::Setting);
        }
        let resp = ui.interact(slot_rect(y), id.with("setting"), Sense::click());
        egui::Popup::menu(&resp).show_fit(|ui| {
            ui.set_min_width(220.0);
            for c in ["Copy Channel Strip Setting", "Paste Channel Strip Setting", "Paste Channel Strip Setting Plug-ins Only", "Paste Channel Strip Setting Sends Only", "Reset Channel Strip Setting", "Remove Bypassed Plug-ins"] {
                if ui.button(c).clicked() {
                    app.mix.selected = [i].into_iter().collect();
                    crate::mixercmd::run(app, &ui.ctx().clone(), c);
                    ui.close();
                }
            }
            // (the saved settings, Next / Previous, Save as, performances: mixwin.rs)
            crate::mixwin::setting_menu(app, ui, i);
        });
        y += 24.0;
    }
    // the gain reduction meter (the strip's compressors and limiters)
    if shown(app, "Gain Reduction Meter") && !is_vca {
        let gr = app.engine.lock().map(|e| match fx_strip(i) {
            FxStrip::Track(t) => e.gr.get(t).copied().unwrap_or(0.0),
            FxStrip::Aux(a) => e.aux_gr.get(a).copied().unwrap_or(0.0),
            FxStrip::Master => e.master_gr,
        }).unwrap_or(0.0);
        let gm = Rect::from_min_size(pos2(r.min.x + 8.0, y), vec2(r.width() - 16.0, 7.0));
        p.rect_filled(gm, 2.0, look::lcd_bg());
        if gr > 0.05 {
            // right to left, 0 to 30 dB (Logic's meter fills from the right)
            let f = (gr / 30.0).sqrt().clamp(0.0, 1.0);
            p.rect_filled(Rect::from_min_max(pos2(gm.max.x - f * gm.width(), gm.min.y + 1.0), pos2(gm.max.x, gm.max.y - 1.0)), 1.0, Color32::from_rgb(0xf0, 0xb0, 0x30));
        }
        let gresp = ui.interact(gm.expand2(vec2(0.0, 2.0)), id.with("gr"), Sense::click()).on_hover_text(format!("Gain Reduction: {gr:.1} dB"));
        crate::mixext::gr_clicked(app, ui, &gresp, i);
        y += 11.0;
    }
    // the EQ slot: a click opens the Channel EQ; with one on the strip, its curve
    if shown(app, "EQ Thumbnail") && is_track {
        let eq_r = slot_rect(y);
        match app.eqs.get(&i).copied() {
            Some(e) => {
                p.rect_filled(eq_r, 4.0, look::lcd_bg());
                let pts: Vec<egui::Pos2> = (0..=40).map(|k| {
                    let f = 20.0 * 1000f32.powf(k as f32 / 40.0);
                    pos2(eq_r.min.x + k as f32 / 40.0 * eq_r.width(), eq_r.center().y - crate::eq::response(&e, f).clamp(-18.0, 18.0) / 18.0 * 8.0)
                }).collect();
                p.add(egui::Shape::line(pts, Stroke::new(1.2, Color32::from_rgb(0x9c, 0xe0, 0xff))));
            }
            None => slot(&p, y, "EQ", None),
        }
        let eresp = ui.interact(eq_r, id.with("eqslot"), Sense::click()).on_hover_text("Channel EQ (Shift-click: Linear Phase EQ; Ctrl-click: remove)");
        crate::mixext::eq_clicked(app, ui, &eresp, i);
        y += 26.0;
    } else if shown(app, "EQ Thumbnail") {
        y += 26.0;
    }
    let instrument = is_track.then(|| app.project.as_ref().and_then(|pr| pr.tracks.get(i)).and_then(|t| t.plugins.iter().find(|u| u.slot == 2)).map(|u| u.name.clone())).flatten();
    let inst_track = matches!(kind, Some(TrackKind::Instrument) | Some(TrackKind::Drummer));
    if inst_track && shown(app, "MIDI Effects") {
        y = crate::midifx::strip_slots(app, ui, &p, r, y, i);
    }
    // the input / instrument slot
    if shown(app, "Input / Instrument") && !is_vca {
        crate::mixmulti::row(app, "Input", y);
        let ir = slot_rect(y);
        match kind {
            Some(TrackKind::Instrument) => slot(&p, y, instrument.as_deref().unwrap_or("Sampler"), Some(Color32::from_rgb(0x2f, 0x8f, 0x3a))),
            Some(TrackKind::Drummer) => slot(&p, y, instrument.as_deref().unwrap_or("Drum Kit"), Some(Color32::from_rgb(0x9a, 0x7a, 0x1e))),
            // (the recording's input unless the strip is set to none or a bus)
            Some(TrackKind::Audio) => slot(&p, y, &app.mix.inputs.get(&i).map_or_else(|| crate::recording::input_label(app, i).to_string(), |x| mixstate::in_label(*x)), None),
            None if aux.is_some() => {
                let bus = app.auxes.get(aux.unwrap()).map_or(0, |a| a.bus);
                let label = crate::multiout::aux_input_label(app, aux.unwrap()).unwrap_or_else(|| format!("Bus {}", bus + 1));
                slot(&p, y, &label, None);
            }
            None => {
                // (the output's stereo link)
                p.rect_filled(ir, 4.0, look::group_bg());
                crate::glyphs::paint(&p, ir, crate::glyphs::ph::INTERSECT, 14.0, look::text_dim());
            }
        }
        if inst_track {
            crate::brfocus::triangle(app, ui, ir, i, crate::brfocus::Target::Instrument);
        }
        let resp = ui.interact(ir, id.with("input"), Sense::click());
        if inst_track {
            crate::instwin::slot_menu(app, &resp, i);
            if resp.on_hover_text("Open the instrument's window (right-click: choose the instrument)").clicked() {
                app.plugin_window = Some(i);
            }
        } else if kind == Some(TrackKind::Audio) {
            egui::Popup::menu(&resp).show_fit(|ui| {
                // one input slot for the strip and for recording: the sound card's two inputs
                // (recording::InputSel) or none or a bus (mixstate::Input)
                ui.set_min_width(160.0);
                let rec = app.rec.inputs.get(&i).copied().unwrap_or_default();
                let own = app.mix.inputs.get(&i).copied();
                let mut pick: Option<Result<crate::recording::InputSel, Input>> = None;
                // the search field: typing lists the matching inputs and buses (Logic's Input slot menu)
                let sid = ui.scope_id().with(("input-search", i));
                let mut q: String = ui.data(|d| d.get_temp(sid)).unwrap_or_default();
                ui.add(egui::TextEdit::singleline(&mut q).hint_text("Search").desired_width(170.0));
                ui.data_mut(|d| d.insert_temp(sid, q.clone()));
                if !q.trim().is_empty() {
                    let (ins, buses) = crate::mixext::input_matches(app, &q);
                    egui::ScrollArea::vertical().max_height(360.0).show(ui, |ui| {
                        for s in ins {
                            if ui.add(egui::Button::selectable(own.is_none() && rec == s, s.label())).clicked() {
                                pick = Some(Ok(s));
                            }
                        }
                        for b in buses {
                            if ui.add(egui::Button::selectable(own == Some(Input::Bus(b)), crate::mixext::io_label(app, crate::mixext::Io::Bus(b), true))).clicked() {
                                pick = Some(Err(Input::Bus(b)));
                            }
                        }
                    });
                    ui.separator();
                }
                if ui.add(egui::Button::selectable(own == Some(Input::None), "No Input")).clicked() {
                    pick = Some(Err(Input::None));
                }
                ui.separator();
                ui.menu_button_fit("Input", |ui| {
                    for s in crate::recording::InputSel::ALL {
                        if ui.add(egui::Button::selectable(own.is_none() && rec == s, s.label())).clicked() {
                            pick = Some(Ok(s));
                        }
                    }
                    ui.separator();
                    // (the sound card is opened as one stereo pair)
                    for k in 3..=8 {
                        ui.add_enabled(false, egui::Button::new(format!("Input {k}")));
                    }
                });
                ui.menu_button_fit("Bus", |ui| {
                    if let Some(b) = bus_menu(ui, app, match own { Some(Input::Bus(b)) => Some(b), _ => None }) {
                        pick = Some(Err(Input::Bus(b)));
                    }
                });
                if let Some(v) = pick {
                    mixstate::checkpoint(app, "Input");
                    match v {
                        Ok(s) => {
                            app.rec.inputs.insert(i, s);
                            app.mix.inputs.remove(&i);
                        }
                        Err(x) => crate::settings11::set_input_selected(app, i, x),
                    }
                    app.dirty = true;
                    ui.close();
                }
            });
        } else if let Some(a) = aux {
            egui::Popup::menu(&resp).show_fit(|ui| {
                let cur = app.auxes.get(a).map(|x| x.bus);
                ui.label(egui::RichText::new("Bus").color(look::text_dim()));
                if let Some(b) = bus_menu(ui, app, cur) {
                    mixstate::checkpoint(app, "Input");
                    if let Some(x) = app.auxes.get_mut(a) {
                        x.bus = b;
                    }
                    app.dirty = true;
                    app.load_engine();
                }
            });
        }
        y += 24.0;
    }
    // the Audio FX (Logic's blue slots), then an empty one
    if shown(app, "Audio Effects") && !is_vca {
        crate::mixmulti::row(app, "Audio FX", y);
        let chain = mixstate::inserts(app, i);
        // (every slot row at every pane height, as Logic: a short pane clips from the top instead)
        let max_slots = 6;
        for (k, u) in chain.iter().enumerate().take(max_slots) {
            let sr = slot_rect(y);
            app.mix.slot_rects.push((sr, i, k));
            if is_track {
                crate::brfocus::triangle(app, ui, sr, i, crate::brfocus::Target::Fx(k));
            }
            // (Low Latency Monitoring's bypass: grey with orange text; it shows once the engine runs)
            let ll = !u.bypass && app.engine.lock().ok().is_some_and(|e| e.ext.ll_bypassed.get(i).and_then(|v| v.get(k).copied()).unwrap_or(false));
            // (an inactive strip, Only load plug-ins needed for project playback: dimmed)
            let idle = crate::dynload::inactive(app, i);
            let fill = if u.bypass || ll || crate::substitution::effect_missing(app, u) { Color32::from_gray(0x55) } else if idle { Color32::from_rgb(0x2a, 0x3a, 0x55) } else { Color32::from_rgb(0x1f, 0x5f, 0xc8) };
            p.rect_filled(sr, 4.0, fill);
            // a side chain: a left-pointing arrow after the name (Logic's ◂), its source in the tip
            let side = app.side.by_slot.get(&(i, k)).copied();
            // (a hosted plug-in's short name from the Plug-in Manager: 7 characters narrow, 9 wide)
            let label = crate::hosting::slot_label(&u.name, app.mix.narrow);
            let shown_name = if side.is_some() { format!("{label} ◂") } else { label };
            // (a plug-in Studio doesn't have: dimmed and italic, as Logic shows unavailable plug-ins)
            if crate::substitution::effect_missing(app, u) {
                let mut job = egui::text::LayoutJob::single_section(shown_name.clone(), egui::TextFormat { font_id: look::regular(11.0), color: look::text_dim(), italics: true, ..Default::default() });
                job.wrap.max_width = f32::INFINITY;
                let g2 = p.layout_job(job);
                p.with_clip_rect(sr.shrink(2.0)).galley(sr.center() - g2.size() / 2.0, g2, look::text_dim());
            } else {
                p.with_clip_rect(sr.shrink(2.0)).text(sr.center(), Align2::CENTER_CENTER, &shown_name, look::regular(11.0), if ll { LL_ORANGE } else if u.bypass || idle { look::text_dim() } else { Color32::WHITE });
            }
            let hover = ui.rect_contains_pointer(sr);
            let bypass_r = Rect::from_min_size(sr.min, vec2(14.0, sr.height()));
            let arrow_r = Rect::from_min_max(pos2(sr.max.x - 14.0, sr.min.y), sr.max);
            let body_r = Rect::from_min_max(pos2(bypass_r.max.x, sr.min.y), pos2(arrow_r.min.x, sr.max.y));
            if hover {
                // the power button and the menu arrow appear on hover, as Logic's
                p.rect_filled(bypass_r.shrink(1.0), 3.0, fill);
                crate::glyphs::paint(&p, bypass_r, crate::glyphs::ph::POWER, 11.0, if u.bypass { look::text_dim() } else { Color32::WHITE });
                p.rect_filled(arrow_r.shrink(1.0), 3.0, fill);
                crate::glyphs::paint(&p, arrow_r, crate::glyphs::ph::CARET_DOWN, 10.0, Color32::WHITE);
            }
            let toggle_bypass = |app: &mut App| {
                mixstate::checkpoint(app, "Bypass Plug-in");
                mixstate::edit_inserts(app, i, |v| {
                    if let Some(x) = v.get_mut(k) {
                        x.bypass = !x.bypass;
                    }
                });
                app.load_engine();
            };
            // clicking Bypass and swiping up or down sets every swiped slot to the same state
            let bresp = ui.interact(bypass_r, id.with(("bypass", k)), Sense::click_and_drag()).on_hover_text("Bypass");
            let swipe_id = egui::Id::new("mixer-swipe-bypass");
            if bresp.clicked() {
                toggle_bypass(app);
            } else if bresp.drag_started() {
                ui.ctx().data_mut(|d| d.insert_temp(swipe_id, (i, !u.bypass)));
                toggle_bypass(app);
            }
            if let Some((si, state)) = ui.ctx().data(|d| d.get_temp::<(usize, bool)>(swipe_id)) {
                if !ui.input(|x| x.pointer.primary_down()) {
                    ui.ctx().data_mut(|d| d.remove::<(usize, bool)>(swipe_id));
                } else if si == i
                    && u.bypass != state
                    && ui.ctx().pointer_latest_pos().is_some_and(|q| q.y >= sr.min.y && q.y < sr.max.y + 2.0)
                {
                    mixstate::edit_inserts(app, i, |v| {
                        if let Some(x) = v.get_mut(k) {
                            x.bypass = state;
                        }
                    });
                    app.load_engine();
                }
            }
            let body = ui.interact(body_r, id.with(("fxslot", k)), Sense::click_and_drag()).on_hover_text(match side {
                Some(c) => format!("{}\nSide Chain: {}", crate::hosting::slot_tip(app, i, k, &u.name), crate::sidechain::label_of(app, c)),
                None => crate::hosting::slot_tip(app, i, k, &u.name),
            });
            if body.clicked() && crate::dynload::activate(app, i) {
                // (a click on an inactive plug-in loads the strip's plug-ins)
            } else if body.clicked() {
                if ui.input(|i| i.modifiers.command) {
                    // Command-click: the plug-in goes
                    crate::mixext::remove_insert(app, i, k);
                } else if ui.input(|i| i.modifiers.alt) {
                    // Option-click: bypass (Logic's shortcut)
                    toggle_bypass(app);
                } else {
                    app.mix.fx_window = Some((i, k));
                }
            }
            if body.drag_started() {
                app.mix.slot_drag = Some((i, k));
            }
            let arrow = ui.interact(arrow_r, id.with(("fxmenu", k)), Sense::click());
            let mut picked = None;
            let sur_menu = is_master && crate::surround::active(app);
            egui::Popup::menu(&arrow).show_fit(|ui| picked = if sur_menu { crate::surround_ui::master_plugin_menu(app, ui, Some(&u.name)) } else { plugin_menu(ui, Some(&u.name), is_master || aux.is_some(), crate::fxformat::fmt(app, i) == lg_fx::avail::Fmt::Mono, is_master, (!is_master).then(|| crate::stripfmt::menu_ctx(app, i, k))) });
            body.context_menu_fit(|ui| {
                if let Some(x) = if sur_menu { crate::surround_ui::master_plugin_menu(app, ui, Some(&u.name)) } else { plugin_menu(ui, Some(&u.name), is_master || aux.is_some(), crate::fxformat::fmt(app, i) == lg_fx::avail::Fmt::Mono, is_master, (!is_master).then(|| crate::stripfmt::menu_ctx(app, i, k))) } {
                    picked = Some(x);
                }
            });
            if let Some(choice) = picked {
                mixstate::checkpoint(app, if choice.is_some() { "Insert Plug-in" } else { "Remove Plug-in" });
                let inserted = choice.is_some();
                mixstate::edit_inserts(app, i, |v| match choice {
                    Some(n) => {
                        // Channel EQ and Linear Phase EQ share their parameters: swapping one
                        // for the other keeps the setting
                        let eqs = ["Channel EQ", "Linear Phase EQ"];
                        let keep = (eqs.contains(&v[k].name.as_str()) && eqs.contains(&n.as_str())).then(|| (v[k].params.clone(), v[k].preset.clone()));
                        v[k] = mixstate::new_plugin(&n);
                        if let Some((params, preset)) = keep {
                            v[k].params = params;
                            v[k].preset = preset;
                        }
                    }
                    None => {
                        v.remove(k);
                    }
                });
                if app.mix.fx_window == Some((i, k)) {
                    app.mix.fx_window = None;
                }
                if inserted && app.logic_settings.on(crate::prefs::OPEN_ON_INSERT) {
                    app.mix.fx_window = Some((i, k));
                }
                app.load_engine();
            }
            y += 22.0;
        }
        // the last empty slot: half height, works as a full one
        let er = Rect::from_min_size(pos2(r.min.x + 8.0, y), vec2(r.width() - 16.0, 10.0));
        app.mix.slot_rects.push((er, i, chain.len()));
        p.rect_filled(er, 3.0, look::group_bg());
        let eresp = ui.interact(er, id.with("fxadd"), Sense::click());
        let mut picked = None;
        let sur_menu = is_master && crate::surround::active(app);
        // (an inactive strip's empty slot offers Activate Plug-ins first)
        let idle_strip = crate::dynload::inactive(app, i);
        let mut activate = false;
        egui::Popup::menu(&eresp).show_fit(|ui| {
            if idle_strip {
                if ui.button("Activate Plug-ins").clicked() {
                    activate = true;
                    ui.close();
                }
                ui.separator();
            }
            picked = if sur_menu { crate::surround_ui::master_plugin_menu(app, ui, None) } else { plugin_menu(ui, None, is_master || aux.is_some(), crate::fxformat::fmt(app, i) == lg_fx::avail::Fmt::Mono, is_master, (!is_master).then(|| crate::stripfmt::menu_ctx(app, i, chain.len()))) }
        });
        if activate {
            crate::dynload::activate(app, i);
        }
        if let Some(Some(n)) = picked.filter(|_| chain.len() < mixstate::MAX_INSERTS) {
            mixstate::checkpoint(app, "Insert Plug-in");
            mixstate::edit_inserts(app, i, |v| v.push(mixstate::new_plugin(&n)));
            // (a Mastering Assistant analyzes the mix when it is added)
            crate::maassist::on_insert(app, i, mixstate::inserts(app, i).len().saturating_sub(1));
            // (Settings ▸ View ▸ Mixer ▸ Open plug-in window on insertion)
            if app.logic_settings.on(crate::prefs::OPEN_ON_INSERT) {
                app.mix.fx_window = Some((i, mixstate::inserts(app, i).len() - 1));
            }
            app.load_engine();
        }
        y += 14.0;
    }
    // the sends: each "Bus N" with its level knob; the empty slot below adds one
    if shown(app, "Sends") && (is_track || aux.is_some()) {
        crate::mixmulti::row(app, "Sends", y);
        let list = app.sends.get(&i).cloned().unwrap_or_default();
        for (k, snd) in list.iter().enumerate() {
            let sr = Rect::from_min_size(pos2(r.min.x + 8.0, y), vec2(r.width() - 34.0, 20.0));
            let on_faders = app.sends_on_faders == Some(snd.bus);
            // (a send Low Latency Monitoring turns off: grey with orange text)
            let ll = app.engine.lock().ok().is_some_and(|e| e.ext.low_latency && e.ext.tracks.get(i).is_some_and(|s| s.low_latency && !s.sends.get(k).copied().unwrap_or_default().low_latency_safe));
            p.rect_filled(sr, 4.0, if ll { Color32::from_gray(0x55) } else if on_faders { Color32::from_rgb(0x3c, 0x7c, 0xb0) } else { Color32::from_rgb(0x2a, 0x5a, 0x86) });
            p.with_clip_rect(sr.shrink(2.0)).text(sr.center(), Align2::CENTER_CENTER, crate::mixext::send_label(app, snd.bus), look::regular(11.0), if ll { LL_ORANGE } else { Color32::WHITE });
            let kc = pos2(r.max.x - 16.0, y + 10.0);
            let kr = ui.interact(Rect::from_center_size(kc, vec2(18.0, 18.0)), id.with(("send", k)), Sense::click_and_drag()).on_hover_text(format!("Send to Bus {}: {:.1} dB{}", snd.bus + 1, snd.level_db, if snd.pre { " (pre fader)" } else { "" }));
            p.circle_filled(kc, 8.0, Color32::from_gray(0x55));
            let f = db_to_frac(snd.level_db);
            let ang = std::f32::consts::PI * (0.75 + 1.5 * f);
            p.line_segment([kc, kc + vec2(ang.cos(), ang.sin()) * 6.5], Stroke::new(1.6, Color32::WHITE));
            crate::mixext::send_ring(app, &p, kc, i, k, snd.pre);
            let mut changed = None;
            if kr.drag_started() || kr.double_clicked() {
                mixstate::checkpoint(app, "Send Level");
            }
            if kr.dragged() {
                let nf = (f - kr.drag_delta().y / 120.0).clamp(0.0, 1.0);
                changed = Some(frac_to_db(nf).min(6.0));
            }
            let pts = crate::finescroll::points(ui, &kr);
            if pts != 0.0 {
                changed = Some(frac_to_db((f + pts / crate::finescroll::FULL_RANGE_POINTS).clamp(0.0, 1.0)).min(6.0));
            }
            if kr.double_clicked() {
                changed = Some(0.0);
            }
            if let Some(db) = changed {
                // a group linking this send moves its members' sends by as much
                let others: Vec<usize> = mixstate::active_group(app, i).filter(|g| app.mix.groups[*g].links_send(k)).map(|g| app.mix.group_of.iter().filter(|(s, x)| **x == g && **s != i).map(|(s, _)| *s).collect()).unwrap_or_default();
                let d = db - snd.level_db;
                let others = crate::settings11::send_followers(app, i, others);
                if let Some(x) = app.sends.get_mut(&i).and_then(|v| v.get_mut(k)) {
                    x.level_db = db;
                }
                for o in others {
                    if let Some(x) = app.sends.get_mut(&o).and_then(|v| v.get_mut(k)) {
                        x.level_db = (x.level_db + d).clamp(-90.0, 6.0);
                    }
                }
                app.dirty = true;
                app.load_engine();
            }
            let sresp = ui.interact(sr, id.with(("sendslot", k)), Sense::click());
            // (Shift-click: its destination flashes; Command-click: the send goes)
            if crate::mixext::send_click(app, ui, &sresp, i, k) {
                y += 22.0;
                continue;
            }
            egui::Popup::menu(&sresp).show_fit(|ui| {
                ui.set_min_width(160.0);
                let mut edit: Option<Box<dyn FnOnce(&mut Vec<crate::app::SendSlot>)>> = None;
                // (Independent Pan, Post Pan / Post Fader / Pre Fader, Copy Fader to Send…)
                crate::mixext::send_menu(app, ui, i, k);
                if ui.button("No Send").clicked() {
                    mixstate::checkpoint(app, "Send");
                    crate::mixext::remove_send(app, i, k);
                    ui.close();
                }
                ui.separator();
                ui.menu_button_fit("Bus", |ui| {
                    if let Some(b) = bus_menu(ui, app, Some(snd.bus)) {
                        edit = Some(Box::new(move |v| v[k].bus = b));
                    }
                });
                if let Some(f) = edit {
                    mixstate::checkpoint(app, "Send");
                    if let Some(v) = app.sends.get_mut(&i) {
                        f(v);
                    }
                    // a bus without an aux gets one, as Logic makes it
                    let buses: Vec<usize> = app.sends.get(&i).map(|v| v.iter().map(|s| s.bus).collect()).unwrap_or_default();
                    for b in buses {
                        if !app.auxes.iter().any(|a| a.bus == b) {
                            mixstate::new_aux(app, Some(b));
                        }
                    }
                    app.dirty = true;
                    app.load_engine();
                    ui.close();
                }
            });
            y += 22.0;
        }
        let er = slot_rect(y);
        slot(&p, y, "Sends", None);
        let eresp = ui.interact(er, id.with("sendadd"), Sense::click());
        egui::Popup::menu(&eresp).show_fit(|ui| {
            ui.set_min_width(160.0);
            ui.label(egui::RichText::new("Bus").color(look::text_dim()));
            if let Some(b) = bus_menu(ui, app, None) {
                // an aux can't send into the bus it takes in
                if aux.is_none_or(|a| app.auxes.get(a).is_none_or(|x| x.bus != b)) {
                    mixstate::checkpoint(app, "Send");
                    crate::mixext::add_send_selected(app, i, b);
                }
            }
        });
        y += 24.0;
    }
    // the output
    if shown(app, "Output") && !is_vca {
        crate::mixmulti::row(app, "Output", y);
        // (Settings ▸ View ▸ Mixer: Show “Mastering Assistant” Button in Stereo Output)
        if is_master && app.logic_settings.get(crate::mixext::MA_BUTTON) == "0" {
        } else if is_master {
            slot(&p, y, "Mastering", None);
            let resp = ui.interact(slot_rect(y), id.with("mastering"), Sense::click()).on_hover_text("Mastering Assistant");
            if resp.clicked() {
                crate::mixercmd::run(app, &ui.ctx().clone(), "Mastering Assistant…");
            }
        } else {
            let o = mixstate::output_of(app, i);
            slot(&p, y, &mixstate::out_label(o), None);
            let resp = ui.interact(slot_rect(y), id.with("output"), Sense::click());
            let flashed = crate::mixext::dest_flash(app, ui, &resp, i, false);
            if !flashed { egui::Popup::menu(&resp).show_fit(|ui| {
                ui.set_min_width(170.0);
                let mut pick = None;
                if ui.add(egui::Button::selectable(o == Out::Stereo, "Stereo Output")).clicked() {
                    pick = Some(Out::Stereo);
                }
                ui.separator();
                if ui.add(egui::Button::selectable(o == Out::Off, "No Output")).clicked() {
                    pick = Some(Out::Off);
                }
                ui.separator();
                ui.menu_button_fit("Output", |ui| {
                    if ui.add(egui::Button::selectable(o == Out::Stereo, "Stereo Output")).clicked() {
                        pick = Some(Out::Stereo);
                    }
                    if ui.add(egui::Button::selectable(o == Out::Surround, "Surround")).clicked() {
                        pick = Some(Out::Surround);
                    }
                    // (the interface's other pairs, and Mono on a mono strip: outstrips.rs)
                    crate::outstrips::output_items(app, ui, i, o, &mut pick);
                });
                // (Spatial Audio: the 3D Object Panner, and Pan back to a bed track)
                crate::surround_ui::output_items(app, ui, o, &mut pick);
                ui.menu_button_fit("Bus", |ui| {
                    if let Some(b) = bus_menu(ui, app, match o { Out::Bus(b) => Some(b), _ => None }) {
                        // an aux can't feed its own input
                        if aux.is_none_or(|a| app.auxes.get(a).is_none_or(|x| x.bus != b)) {
                            pick = Some(Out::Bus(b));
                        }
                    }
                });
                if let Some(v) = pick {
                    crate::mixext::set_output_selected(app, i, v);
                    ui.close();
                }
            }); }
        }
        y += 24.0;
    }
    // (a Multi Output instrument: Add / Delete for the auxes of outputs 3-4, 5-6 ...)
    if is_track && crate::mixmulti::is_multi(app, i) {
        y = crate::mixmulti::buttons(app, ui, id, r, y, i);
    }
    // (a short Mixer leaves out the group and automation rows so the fader keeps its room)
    if true {
        // the group slot
        if shown(app, "Group") && !is_master {
            let g = app.mix.group_of.get(&i).copied();
            let label = crate::mixext::group_label(app, i).unwrap_or_else(|| "Group".into());
            slot(&p, y, &label, g.map(|_| crate::mixext::group_color(app)));
            let resp = ui.interact(slot_rect(y), id.with("group"), Sense::click());
            // (Option-click: the groups assigned last)
            let resp = if resp.clicked() && ui.input(|x| x.modifiers.alt) {
                mixstate::checkpoint(app, "Group");
                let last = app.tm.mx.last_groups.clone();
                crate::mixext::set_groups(app, i, &last);
                ui.interact(Rect::NOTHING, id.with("group-none"), Sense::hover())
            } else {
                resp
            };
            egui::Popup::menu(&resp).show_fit(|ui| {
                ui.set_min_width(180.0);
                if ui.button("Open Group Settings…").clicked() {
                    app.mix.group_window = g.or((!app.mix.groups.is_empty()).then_some(0));
                    ui.close();
                }
                ui.separator();
                let mut pick: Option<Option<usize>> = None;
                if ui.add(egui::Button::selectable(g.is_none(), "No Group")).clicked() {
                    pick = Some(None);
                }
                ui.separator();
                for (k, grp) in app.mix.groups.iter().enumerate() {
                    if ui.add(egui::Button::selectable(crate::mixext::groups_of(app, i).contains(&k), grp.label(k))).clicked() {
                        pick = Some(Some(k));
                    }
                }
                let n = app.mix.groups.len();
                // (a project has 64 groups at most)
                if n < 64 && ui.button(format!("Group {}: (new)", n + 1)).clicked() {
                    pick = Some(Some(n));
                }
                if let Some(choice) = pick {
                    mixstate::checkpoint(app, "Group");
                    match choice {
                        Some(k) => {
                            if k == app.mix.groups.len() {
                                let mut ng = mixstate::Group::new();
                                if let Some(m) = app.tm.mx.group_default {
                                    ng.mask = m;
                                }
                                app.mix.groups.push(ng);
                                app.mix.group_window = Some(k);
                            }
                            // (Shift: one more group; a group the strip is in: out of it)
                            crate::mixext::choose_group(app, i, k, ui.input(|x| x.modifiers.shift));
                        }
                        None => crate::mixext::set_groups(app, i, &[]),
                    }
                    app.dirty = true;
                    ui.close();
                }
            });
            y += 22.0;
        }
        if shown(app, "part:Automation") {
            let mode = if is_track { app.auto_mode.get(&i).copied().unwrap_or_default() } else { Default::default() };
            let on = !matches!(mode, crate::automation::AutoMode::Off);
            let label = if is_track { crate::mixext::auto_mode_label(app, i) } else { format!("{mode:?}") };
            slot(&p, y, &label, on.then(|| Color32::from_rgb(0x3a, 0x6e, 0x3a)));
            let aresp = ui.interact(slot_rect(y), id.with("automode"), Sense::click());
            crate::mixext::auto_mode_menu(app, &aresp, i);
            y += 26.0;
        }
    }
    // the pan knob (a Surround Panner / 3D Object Panner on strips routed to surround)
    if !is_vca && !is_master && matches!(mixstate::output_of(app, i), Out::Surround | Out::Object) {
        crate::surround_ui::pan_control(app, ui, &p, r, y, i);
        y += 40.0;
    } else if shown(app, "Pan Knob") && !is_vca && !is_master {
        // (Pan / Balance, Stereo Pan, the Binaural Panner, the Channel Mode button: mixext.rs)
        if crate::mixext::pan_control(app, ui, &p, r, y, i, &mut pan) {
            out = Some(());
        }
        y += 40.0;
    } else if !is_vca {
        y += 40.0;
    }
    // the VCA slot (shown once there are VCAs)
    if !app.mix.vcas.is_empty() && shown(app, "VCA") && i < VCA {
        let v = app.mix.vca_of.get(&i).copied();
        slot(&p, y, &v.and_then(|v| app.mix.vcas.get(v)).map_or("VCA".into(), |x| x.name.clone()), v.map(|_| Color32::from_rgb(0x8a, 0x5a, 0x2a)));
        let resp = ui.interact(slot_rect(y), id.with("vca"), Sense::click());
        let flashed = crate::mixext::dest_flash(app, ui, &resp, i, true);
        if !flashed { egui::Popup::menu(&resp).show_fit(|ui| {
            let mut pick: Option<Option<usize>> = None;
            if ui.add(egui::Button::selectable(v.is_none(), "No VCA")).clicked() {
                pick = Some(None);
            }
            ui.separator();
            for (k, x) in app.mix.vcas.iter().enumerate() {
                if ui.add(egui::Button::selectable(v == Some(k), &x.name)).clicked() {
                    pick = Some(Some(k));
                }
            }
            if ui.button("New VCA").clicked() {
                let n = mixstate::new_vca(app, &[]);
                pick = Some(Some(n));
            }
            if let Some(c) = pick {
                mixstate::checkpoint(app, "VCA");
                match c {
                    Some(k) => app.mix.vca_of.insert(i, k),
                    None => app.mix.vca_of.remove(&i),
                };
                app.load_engine();
                ui.close();
            }
        }); }
        y += 24.0;
    }
    // readouts: volume, peak
    let rv = Rect::from_min_size(pos2(r.min.x + 8.0, y), vec2(36.0, 18.0));
    let rpk = Rect::from_min_size(pos2(r.max.x - 44.0, y), vec2(36.0, 18.0));
    p.rect_filled(rv, 3.0, look::lcd_bg());
    p.rect_filled(rpk, 3.0, look::lcd_bg());
    p.text(rv.center(), Align2::CENTER_CENTER, if vol <= -90.0 { "-∞".into() } else { format!("{vol:.1}") }, look::regular(10.5), look::lcd_text());
    // (the held peak, its clipping colours, a click resets; typing a fader value: mixext.rs)
    if !is_vca {
        crate::mixext::peak_display(app, ui, &p, rpk, i);
    }
    if crate::mixext::typed_volume(app, ui, rv, i, &mut vol) {
        out = Some(());
    }
    y += 26.0;
    // the fader and meter (Sends on Faders: the send's level, greyed where there's none)
    let bottom_room = BOTTOM_ROOM;
    // (a short Mixer pane: Logic keeps the fader block's size and clips the strip from the top
    // instead, RESIZING.txt "MIXER HEIGHT"; the shortfall shifts the strip up next frame)
    let measured = y - r.min.y;
    if (measured - top_h).abs() > 0.5 {
        ui.ctx().data_mut(|d| d.insert_temp(deficit_id, measured));
        ui.ctx().request_repaint();
    }
    let fh = (r.max.y - bottom_room - y).max(40.0);
    let sof = app.sends_on_faders.filter(|_| is_track || aux.is_some());
    let has_send = sof.is_some_and(|b| app.sends.get(&i).is_some_and(|v| v.iter().any(|s| s.bus == b)));
    let fader_live = sof.is_none() || has_send;
    // (Logic, measured @2x in win-tracks-1-instrument-track.png: a 2 pt black groove 16.5 pt left of
    // the strip's centre, an 11.5 pt #171717 meter from 17 pt right of it, the dB scale between)
    let track = Rect::from_min_size(pos2(r.center().x - 17.5, y), vec2(2.0, fh));
    p.rect_filled(track, 1.0, Color32::from_gray(0x08));
    let meter_r = Rect::from_min_size(pos2(r.center().x + 17.0, y), vec2(11.5, fh));
    p.rect_filled(meter_r, 2.0, Color32::from_gray(0x17));
    // (Peak Hold Time and Return Time)
    let meter = crate::meterball::shown(&app.logic_settings, i, meter);
    let lv = meter.clamp(0.0, 1.0).sqrt().max(crate::meterball::held(i).clamp(0.0, 1.0).sqrt());
    let surround_master = is_master && crate::surround::active(app);
    if surround_master {
        crate::surround_ui::master_meters(app, ui, &p, Rect::from_min_max(pos2(meter_r.min.x, y), pos2(r.max.x - 6.0, y + fh)));
    } else if lv > 0.01 && !is_vca {
        crate::mixext::meter(app, &p, meter_r.shrink2(vec2(1.0, 0.0)), i, meter);
    }
    // the scale between fader and meter, as Logic's: 0 at the top mark, down to 60
    if r.width() >= 80.0 && !surround_master {
        // (labels #9d9d9d centred between groove and meter; the groove's tick marks on its left;
        // a label too close to the one above is left out, so they never overprint)
        let lab_x = (track.max.x + meter_r.min.x) / 2.0 + 1.0;
        for (db, yy) in scale_marks(fh, track.max.y) {
            p.hline(track.min.x - 5.0..=track.min.x - 1.0, yy, Stroke::new(1.0, Color32::from_gray(0x60)));
            p.text(pos2(lab_x, yy), Align2::CENTER_CENTER, format!("{db:.0}"), look::regular(8.5), Color32::from_gray(0x9d));
        }
    }
    // (Trim / Relative modes: the fader at the centre, transparent; a drag trims: autotrim.rs)
    let trim = sof.is_none() && is_track && crate::autotrim::shows(app, i);
    let trim_id = id.with("trim-drag");
    let trim_drag: Option<(f32, f32)> = ui.ctx().data(|d| d.get_temp(trim_id));
    let fy = if trim { track.max.y - trim_drag.map_or(0.5, |x| x.1) * fh } else { track.max.y - db_to_frac(vol) * fh };
    // (Logic's cap: 16 × 34.5 pt, 3 pt corners, #797979 with a 0.5 pt #929292 top rim, the groove
    // showing through it a little, a white 0.5 pt line from 4.5 pt left of the cap across it)
    let cap = Rect::from_center_size(pos2(track.center().x, fy), vec2(16.0, 34.5));
    let cap_fill = if trim {
        Color32::from_gray(0xc8).gamma_multiply(0.4)
    } else if !fader_live { Color32::from_gray(0x60) } else if sof.is_some() { Color32::from_rgb(0x9c, 0xc8, 0xf0) } else if is_vca { Color32::from_rgb(0xe0, 0xa8, 0x60) } else { Color32::from_gray(0xc8) };
    let cap_fill = if cap_fill == Color32::from_gray(0xc8) { Color32::from_gray(0x79) } else { cap_fill };
    p.rect_filled(cap, 3.0, cap_fill);
    p.rect_filled(Rect::from_center_size(cap.center(), vec2(2.0, cap.height() - 2.0)), 0.0, Color32::from_black_alpha(40));
    p.hline(cap.min.x + 2.5..=cap.max.x - 2.5, cap.min.y + 0.5, Stroke::new(0.5, Color32::from_gray(0x92)));
    p.hline(cap.min.x - 4.5..=cap.max.x, cap.center().y, Stroke::new(1.0, Color32::WHITE));
    if fader_live {
        let fresp = ui.interact(Rect::from_min_max(pos2(track.min.x - 12.0, y - 8.0), pos2(track.max.x + 12.0, y + fh + 8.0)), id.with("fader"), Sense::click_and_drag()).on_hover_text(if sof.is_some() { "Send level (double-click: 0 dB)" } else { "Volume (double-click: 0 dB)" });
        if (fresp.drag_started() || fresp.double_clicked()) && !is_master {
            mixstate::checkpoint(app, if sof.is_some() { "Send Level" } else { "Volume" });
        }
        if trim {
            if fresp.drag_started() {
                ui.ctx().data_mut(|d| d.insert_temp(trim_id, (vol, 0.5f32)));
            }
            if let (true, Some((base, _)), Some(pp)) = (fresp.dragged(), ui.ctx().data(|d| d.get_temp::<(f32, f32)>(trim_id)), fresp.interact_pointer_pos()) {
                let f = ((track.max.y - pp.y) / fh).clamp(0.0, 1.0);
                ui.ctx().data_mut(|d| d.insert_temp(trim_id, (base, f)));
                vol = crate::autotrim::trimmed(base, f);
                out = Some(());
            }
            if fresp.drag_stopped() {
                ui.ctx().data_mut(|d| d.remove::<(f32, f32)>(trim_id));
            }
        } else if fresp.dragged() {
            if ui.input(|i| i.modifiers.shift) {
                // Shift: finer steps
                vol = crate::mixext::fine_fader(vol, fresp.drag_delta().y, fh);
            } else {
                let f = ((track.max.y - fresp.interact_pointer_pos().map_or(fy, |pp| pp.y)) / fh).clamp(0.0, 1.0);
                vol = frac_to_db(f).min(6.0);
            }
            out = Some(());
        }
        let pts = crate::finescroll::points(ui, &fresp);
        if pts != 0.0 {
            let nv = frac_to_db((db_to_frac(vol) + pts / crate::finescroll::FULL_RANGE_POINTS).clamp(0.0, 1.0)).min(6.0);
            if nv != vol {
                vol = nv;
                out = Some(());
            }
        }
        if fresp.double_clicked() || (fresp.clicked() && ui.input(|i| i.modifiers.alt)) {
            vol = 0.0;
            out = Some(());
        }
    }
    // Mute, Solo
    let by = r.max.y - bottom_room + 8.0;
    let mr = Rect::from_min_size(pos2(r.center().x - 30.0, by), vec2(26.0, 20.0));
    let sr = Rect::from_min_size(pos2(r.center().x + 4.0, by), vec2(26.0, 20.0));
    if kind.is_some() || aux.is_some() || is_vca {
        // (slide over them, Command-click all, Option-click exclusive, solo-safe: mixext.rs)
        if crate::mixext::ms_buttons(app, ui, &p, mr, sr, i, &mut mute, &mut solo) {
            out = Some(());
        }
    }
    crate::mixext::strip_buttons(app, ui, &p, r, by, mr, sr, i, kind);
    crate::multiout::strip_buttons(app, ui, &p, r, by, i);
    // the name: click selects (Shift / ⌘: adds), right-click: Logic's strip name menu
    if shown(app, "part:Track Name") {
        let nr = Rect::from_min_size(pos2(r.min.x + 4.0, r.max.y - 26.0), vec2(r.width() - 8.0, 20.0));
        let c = if is_vca { Color32::from_rgb(0xe0, 0xa8, 0x60) } else if aux.is_some() { Color32::from_rgb(0x5a, 0x9a, 0xd8) } else { kind.map_or(look::text_dim(), look::region_color) };
        // (the colour, two lines, renaming by double-click, dragging to reorder: mixext.rs)
        let nresp = crate::mixext::name_field(app, ui, &p, nr, i, name, c);
        if nresp.clicked() {
            let add = ui.input(|i| i.modifiers.shift || i.modifiers.command);
            mixstate::select(app, i, add);
        }
        nresp.context_menu_fit(|ui| {
            ui.set_min_width(200.0);
            // (aux strips: Create Track; the Stereo Out: Show Output Track — auxtracks.rs)
            if aux.is_some() || is_master {
                crate::auxtracks::strip_menu(app, ui, i);
                ui.separator();
            }
            if ui.button("Create New VCA").clicked() {
                if !app.mix.selected.contains(&i) {
                    app.mix.selected = [i].into_iter().collect();
                }
                crate::mixercmd::run(app, &ui.ctx().clone(), "Create New VCA");
                ui.close();
            }
            for c in ["Assign Channel Strip Color…", "Rename Channel Strip…"] {
                if ui.button(c).clicked() {
                    app.mix.selected = [i].into_iter().collect();
                    crate::mixext::command(app, &ui.ctx().clone(), c);
                    ui.close();
                }
            }
            ui.separator();
            if let Some(c) = crate::menus::context("mixer-strip-name").iter().find(|x| x.label == "Channel Strip Components").cloned() {
                crate::mixext::components_menu(app, ui, &c);
            }
            if ui.button("Configure Channel Strip Components…").clicked() {
                app.tm.mx.win.components = true;
                ui.close();
            }
        });
    }
    out.map(|_| (vol, pan, mute, solo))
}

/// The Group Settings window (Logic's: the group's name, Enabled, and what it links).
pub fn group_window(app: &mut App, ctx: &egui::Context) {
    crate::settings11::apply_group_pick(app);
    crate::mixplus::spread_region_selection(app);
    crate::mixplus::sync_out(app);
    let Some(g) = app.mix.group_window else { return };
    if g >= app.mix.groups.len() {
        app.mix.group_window = None;
        return;
    }
    let mut open = true;
    let before = app.mix.groups[g].clone();
    let mut grp = before.clone();
    let labels: Vec<String> = app.mix.groups.iter().enumerate().map(|(k, x)| x.label(k)).collect();
    let mut pick = None;
    let mut more: Option<&str> = None;
    egui::Window::new("Group Settings").open(&mut open).collapsible(false).resizable(false).default_width(300.0).show(ctx, |ui| {
        ui.horizontal(|ui| {
            egui::ComboBox::from_id_salt("group-pick").selected_text(&labels[g]).show_ui(ui, |ui| {
                for (k, l) in labels.iter().enumerate() {
                    if ui.selectable_label(k == g, l).clicked() {
                        pick = Some(k);
                        // (Option-click: all the group's members are selected)
                        crate::settings11::group_alt_pick(k, ui.input(|i| i.modifiers.alt));
                    }
                }
            });
            // the More menu at the upper right: the group commands
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.menu_button_fit("···", |ui| {
                    for c in ["Copy Group Settings", "Paste Group Settings", "Add Selected Channel Strips to Selected Groups", "Remove Selected Channel Strips from Selected Groups", "Select Members of Selected Groups", "New Group", "Delete Group", "Delete Unused Groups"] {
                        if ui.button(c).clicked() {
                            more = Some(c);
                            ui.close();
                        }
                    }
                });
            });
        });
        ui.horizontal(|ui| {
            ui.label("Name:");
            // (Logic's Name field: double-click it to edit the name; Return or a click away ends)
            let eid = egui::Id::new(("grp-name-edit", g));
            let editing = ui.data(|d| d.get_temp::<bool>(eid)).unwrap_or(false);
            if editing {
                let r = ui.text_edit_singleline(&mut grp.name);
                if !r.has_focus() && !r.lost_focus() {
                    r.request_focus();
                }
                if r.lost_focus() {
                    ui.data_mut(|d| d.insert_temp(eid, false));
                }
            } else {
                let shown = if grp.name.is_empty() { " ".to_string() } else { grp.name.clone() };
                let r = ui.add(egui::Button::new(shown).frame(true).min_size(egui::vec2(160.0, 0.0)).sense(egui::Sense::click()));
                if r.double_clicked() {
                    ui.data_mut(|d| d.insert_temp(eid, true));
                }
            }
        });
        ui.checkbox(&mut grp.on, "Enabled");
        ui.separator();
        ui.label(egui::RichText::new("Settings").strong());
        for (label, l) in [("Editing (Selection)", mixstate::L_SELECT), ("Track Zoom", (2usize, 0x02u8)), ("Hide Track (H)", mixstate::L_HIDE), ("Record Enable", mixstate::L_RECORD), ("Input Monitoring", mixstate::L_INPUT)] {
            let mut on = grp.links(l);
            if ui.checkbox(&mut on, label).changed() {
                grp.set(l, on);
            }
        }
        crate::mixplus::settings_rows(app, ui, g, &mut grp);
        ui.separator();
        ui.label(egui::RichText::new("Channel Strip").strong());
        for (label, l) in [("Volume", mixstate::L_VOLUME), ("Mute", mixstate::L_MUTE), ("Pan", mixstate::L_PAN), ("Solo", mixstate::L_SOLO), ("Automation Mode", mixstate::L_AUTOMATION), ("Color", mixstate::L_COLOR)] {
            let mut on = grp.links(l);
            if ui.checkbox(&mut on, label).changed() {
                grp.set(l, on);
            }
        }
        ui.horizontal_wrapped(|ui| {
            ui.label("Sends:");
            for k in 0..8 {
                let mut on = grp.links_send(k);
                if ui.checkbox(&mut on, format!("{}", k + 1)).changed() {
                    if on { grp.mask[1] |= 1 << k } else { grp.mask[1] &= !(1 << k) }
                }
            }
        });
    });
    if grp != before {
        mixstate::checkpoint(app, "Group Settings");
        app.mix.groups[g] = grp;
        app.dirty = true;
    }
    if let Some(k) = pick {
        app.mix.group_window = Some(k);
    }
    if let Some(c) = more {
        crate::mixercmd::run(app, ctx, c);
    }
    if !open {
        app.mix.group_window = None;
    }
}

#[cfg(test)]
mod scale_tests {
    #[test]
    fn short_pane_clips_continuously_and_monotonically() {
        let mut last = f32::MAX;
        let mut h = 120.0f32;
        while h < 800.0 {
            let c = super::clip_amount(300.0, h);
            assert!(c <= last + 1e-3 && (last == f32::MAX || last - c <= 0.5 + 1e-3), "h {h}");
            // the fader block keeps its size: rows above are what scroll away
            assert!(h + c - 300.0 - super::BOTTOM_ROOM >= super::MIN_FADER_H - 1e-3);
            last = c;
            h += 0.5;
        }
    }

    #[test]
    fn mixer_scale_never_overprints_at_any_height() {
        for fh in [40.0f32, 80.0, super::MIN_FADER_H, 300.0] {
            let m = super::scale_marks(fh, 500.0);
            assert_eq!(m[0].0, 0.0);
            for w in m.windows(2) {
                assert!(w[1].1 - w[0].1 >= 8.5, "fh {fh}: {:?}", w);
            }
        }
    }
}
