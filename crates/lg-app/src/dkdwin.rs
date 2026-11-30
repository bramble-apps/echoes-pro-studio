//! The Drum Kit Designer window, as Logic's: the kit drawn in perspective (shaded drums with
//! their shells, tilted cymbals, the kick seen head-on), the Exchange pane on its left and the
//! Edit pane on its right. The first click on a piece plays it and opens both panes (the
//! Exchange pane only when other kits have a piece to swap in); a click on the window's
//! background closes them. The Edit pane has the piece's Tune, Damp and Gain (drag up or down,
//! or double-click to type a value), tabs for the toms and the crash cymbals (with an All tab;
//! the ride is edited directly) and, on miked kits, the Leak, Overheads and Room switches. The
//! kit menu, the kit-wide settings and the Mapping view (which notes play which piece) stay.
//!
//! Studio's kits play on one stereo output; the mic mixer's separate outputs aren't there.

#[allow(unused_imports)]
use crate::menuscroll::{PopupFit as _, ResponseFit as _, UiFit as _};
use egui::{pos2, vec2, Align2, Color32, Pos2, Rect, Sense, Shape, Stroke};
use lg_synth::drums_dkd as dkd;

use crate::app::App;
use crate::instwin;
use crate::look;

/// A piece: where it stands (0..1 of the stage) and its size; the order is `drums_dkd`'s.
const LAYOUT: [((f32, f32), f32); dkd::PIECES] = [
    ((0.50, 0.70), 0.17), // kick
    ((0.28, 0.58), 0.085), // snare
    ((0.42, 0.36), 0.065), // tom 1
    ((0.58, 0.36), 0.07), // tom 2
    ((0.74, 0.60), 0.095), // floor tom
    ((0.11, 0.46), 0.075), // hi-hat
    ((0.22, 0.17), 0.095), // crash 1
    ((0.86, 0.22), 0.09), // crash 2
    ((0.80, 0.36), 0.105), // ride
    ((0.93, 0.78), 0.05), // percussion
];

/// Per group: (piece choice, tune, damp, gain) parameter ids of the Studio Drum Kit.
const GROUP_IDS: [(u32, u32, u32, u32); 6] = [(24, 3, 4, 2), (25, 6, 7, 5), (26, 10, 11, 9), (27, 30, 14, 12), (28, 31, 16, 15), (29, 32, 33, 17)];
const GROUP_NAMES: [&str; 6] = ["Kick", "Snare", "Toms", "Hi-Hat", "Cymbals", "Percussion"];

/// What the window remembers per track.
#[derive(Clone, Default)]
struct Ui {
    sel: Option<usize>,
    /// The Exchange and Edit panes are open.
    panes: bool,
    /// The tab of the Edit pane: 0 All, then the pieces of the group (toms, crashes).
    tab: usize,
    /// The exchange piece whose Info is shown.
    info: Option<u8>,
    /// A knob being typed into: (parameter, text).
    typing: Option<(u32, String)>,
}

/// The pieces that share tabs: (the group's pieces) for the toms and the crashes.
fn tab_pieces(sel: usize) -> Option<&'static [usize]> {
    match sel {
        2..=4 => Some(&[2, 3, 4]),
        6 | 7 => Some(&[6, 7]),
        _ => None,
    }
}

/// The parameters (tune, damp, gain) the Edit pane's knobs edit: the group's for All and for the
/// pieces that have no tabs, the piece's own otherwise.
fn knob_ids(sel: usize, tab: usize) -> (u32, u32, u32) {
    let g = dkd::PIECE_GROUP[sel];
    let tabs = tab_pieces(sel);
    let own = sel == 8 || (tabs.is_some() && tab > 0);
    if own {
        let p = match tabs {
            Some(ps) if tab > 0 => ps[tab - 1],
            _ => sel,
        } as u32;
        (dkd::PIECE_TUNE + p, dkd::PIECE_DAMP + p, dkd::PIECE_GAIN + p)
    } else {
        let (_, tu, dm, gn) = GROUP_IDS[g];
        (tu, dm, gn)
    }
}

pub fn window(app: &mut App, ctx: &egui::Context, t: usize) {
    let Some((params, vals)) = instwin::values(app, t) else { return };
    let get = |pid: u32| params.iter().position(|x| x.id == pid).map(|i| vals[i]).unwrap_or(0.0);
    let track = app.project.as_ref().and_then(|p| p.tracks.get(t)).map(|tr| tr.name.clone()).unwrap_or_default();
    let ui_id = egui::Id::unique(("dkd-ui", t));
    let view_id = egui::Id::unique(("dkd-view", t));
    let mut st: Ui = ctx.data(|d| d.get_temp(ui_id)).unwrap_or_default();
    let mut mapping: bool = ctx.data(|d| d.get_temp(view_id)).unwrap_or(false);
    let mut set: Vec<(u32, f32)> = Vec::new();
    let mut play: Option<u8> = None;
    let mut open = true;
    let kit = get(0).round().max(0.0) as u8;
    let multi = dkd::is_multichannel(kit);
    // (a multi-channel kit needs Plug-in Latency Compensation: All, multimic.rs)
    let needs_all = crate::multimic::needs_all(multi, app.mix.compensate);
    let mut set_all = false;
    let resp = egui::Window::new(format!("{track} — Drum Kit Designer")).id(egui::Id::unique(("dkd-window", t))).open(&mut open).collapsible(false).resizable(true).default_size(vec2(1000.0, 600.0)).show(ctx, |ui| {
        // the window's background: a click on it closes the panes (widgets above it win)
        let bg = ui.interact(ui.max_rect(), ui.id().with("bg"), Sense::click());
        ui.horizontal(|ui| {
            ui.menu_button_fit(format!("{} ⌄", lg_synth::drums::KITS.get(kit as usize).copied().unwrap_or("")), |ui| {
                for (k, n) in lg_synth::drums::KITS.iter().enumerate() {
                    if ui.add(egui::Button::selectable(k == kit as usize, *n)).clicked() {
                        set.push((0, k as f32));
                        ui.close();
                    }
                }
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.add(egui::Button::selectable(mapping, "Mapping")).clicked() {
                    mapping = true;
                }
                if ui.add(egui::Button::selectable(!mapping, "Kit")).clicked() {
                    mapping = false;
                }
            });
        });
        if needs_all {
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new(crate::multimic::NOTICE).small());
                if ui.small_button("Set to All").clicked() {
                    set_all = true;
                }
            });
        }
        if mapping {
            egui::ScrollArea::vertical().max_height(480.0).show(ui, |ui| {
                egui::Grid::new("dkd-map").num_columns(3).striped(true).show(ui, |ui| {
                    ui.label(egui::RichText::new("Note").strong());
                    ui.label(egui::RichText::new("Name").strong());
                    ui.label(egui::RichText::new("Piece").strong());
                    ui.end_row();
                    for n in 24..=87u8 {
                        let Some(g) = lg_synth::drums::piece_of(n) else { continue };
                        ui.label(lg_synth::sampler_doc::note_name(n));
                        ui.label(gm_name(n));
                        ui.label(GROUP_NAMES[g as usize]);
                        ui.end_row();
                    }
                });
            });
            return;
        }
        let options: Vec<u8> = st.sel.map(|s| dkd::exchange_options(kit, s)).unwrap_or_default();
        let show_exchange = st.panes && !options.is_empty();
        let show_edit = st.panes && st.sel.is_some();
        let (ex_w, ed_w) = (if show_exchange { 200.0 } else { 0.0 }, if show_edit { 250.0 } else { 0.0 });
        let top = ui.cursor().min;
        let full_w = ui.available_width();
        let stage_h = 380.0;
        let stage = Rect::from_min_size(pos2(top.x + ex_w + if show_exchange { 8.0 } else { 0.0 }, top.y), vec2((full_w - ex_w - ed_w - if show_exchange { 8.0 } else { 0.0 } - if show_edit { 8.0 } else { 0.0 }).max(240.0), stage_h));
        ui.allocate_rect(Rect::from_min_size(top, vec2(full_w, stage_h)), Sense::hover());
        // ---- the Exchange pane
        if show_exchange && let Some(sel) = st.sel {
            let r = Rect::from_min_size(top, vec2(ex_w, stage_h));
            let mut c = ui.new_child(egui::UiBuilder::new().max_rect(r));
            c.painter().rect_filled(r, 8.0, Color32::from_rgb(0x24, 0x22, 0x2b));
            c.add_space(6.0);
            c.label(egui::RichText::new("Exchange").strong().size(14.0));
            c.label(egui::RichText::new(dkd::PIECE_NAMES[sel]).color(look::text_dim()));
            let cur = get(dkd::PIECE_EXCH + sel as u32).round() as u8;
            egui::ScrollArea::vertical().max_height(stage_h - 80.0).id_salt(("dkd-exch", t)).show(&mut c, |ui| {
                let mut rows: Vec<(u8, String)> = vec![(0, format!("{} (own)", lg_synth::drums::KITS.get(kit as usize).copied().unwrap_or("Kit")))];
                rows.extend(options.iter().map(|k| (*k, lg_synth::drums::PIECE_KITS[*k as usize].to_string())));
                for (k, name) in rows {
                    ui.horizontal(|ui| {
                        if ui.add_sized(vec2(ex_w - 56.0, 20.0), egui::Button::selectable(cur == k, name)).clicked() {
                            set.push((dkd::PIECE_EXCH + sel as u32, k as f32));
                            play = Some(dkd::PIECE_NOTES[sel]);
                        }
                        // the Info button: the exchange piece's description
                        let kk = if k == 0 { kit + 1 } else { k };
                        if ui.add(egui::Button::new("i").small()).on_hover_text("Info").clicked() {
                            st.info = if st.info == Some(kk) { None } else { Some(kk) };
                        }
                    });
                }
            });
            if let Some(k) = st.info {
                c.add_space(4.0);
                c.label(egui::RichText::new(dkd::exchange_info(k, sel)).size(11.0).color(look::text_dim()));
            }
        }
        // ---- the stage, in perspective
        let p = ui.painter().clone();
        stage_paint(&p, stage);
        let mut order: Vec<usize> = (0..dkd::PIECES).collect();
        order.sort_by(|a, b| LAYOUT[*a].0 .1.partial_cmp(&LAYOUT[*b].0 .1).unwrap());
        for i in order {
            let ((x, y), size) = LAYOUT[i];
            let c = pos2(stage.min.x + x * stage.width(), stage.min.y + y * stage.height());
            let rad = size * stage.height();
            let hit = piece_rect(i, c, rad);
            let resp = ui.interact(hit, ui.id().with(("piece", i)), Sense::click());
            let selected = st.sel == Some(i);
            draw_piece(&p, i, c, rad, resp.hovered(), selected);
            p.text(pos2(c.x, hit.max.y + 8.0), Align2::CENTER_CENTER, dkd::PIECE_NAMES[i], look::regular(11.0), look::text());
            if resp.clicked() {
                st.sel = Some(i);
                st.panes = true;
                st.info = None;
                // the tab follows the piece clicked
                st.tab = tab_pieces(i).and_then(|ps| ps.iter().position(|q| *q == i)).map(|k| k + 1).unwrap_or(0);
                play = Some(dkd::PIECE_NOTES[i]);
            }
        }
        // ---- the Edit pane
        if show_edit && let Some(sel) = st.sel {
            let r = Rect::from_min_size(pos2(stage.max.x + 8.0, top.y), vec2(ed_w, stage_h));
            let mut c = ui.new_child(egui::UiBuilder::new().max_rect(r));
            c.painter().rect_filled(r, 8.0, Color32::from_rgb(0x24, 0x22, 0x2b));
            c.add_space(6.0);
            c.label(egui::RichText::new("Edit").strong().size(14.0));
            if let Some(ps) = tab_pieces(sel) {
                c.horizontal(|ui| {
                    if ui.add(egui::Button::selectable(st.tab == 0, "All")).clicked() {
                        st.tab = 0;
                    }
                    for (k, q) in ps.iter().enumerate() {
                        if ui.add(egui::Button::selectable(st.tab == k + 1, dkd::PIECE_NAMES[*q])).clicked() {
                            st.tab = k + 1;
                            st.sel = Some(*q);
                            play = Some(dkd::PIECE_NOTES[*q]);
                        }
                    }
                });
            } else {
                c.label(egui::RichText::new(dkd::PIECE_NAMES[sel]).color(look::text_dim()));
            }
            let sel_now = st.sel.unwrap_or(sel);
            let (tu, dm, gn) = knob_ids(sel_now, st.tab);
            let (kr, _) = c.allocate_exact_size(vec2(ed_w - 12.0, 96.0), Sense::hover());
            for (k, (pid, label)) in [(tu, "Tune"), (dm, "Damp"), (gn, "Gain")].iter().enumerate() {
                let Some(prm) = params.iter().find(|x| x.id == *pid).cloned() else { continue };
                let r = Rect::from_min_size(pos2(kr.min.x + 4.0 + k as f32 * 76.0, kr.min.y), vec2(70.0, 92.0));
                let mut v = get(*pid);
                let shown = |x: f32| match *label {
                    "Damp" => format!("{:.0} %", damp_percent(x)),
                    "Gain" => format!("{x:.1} dB"),
                    _ => format!("{x:+.1}"),
                };
                let parse = |s: &str| -> Option<f32> {
                    let n: f32 = s.trim().trim_end_matches(['%', 'B', 'b', 'd', 'D', ' ']).trim().parse().ok()?;
                    Some(if *label == "Damp" { 0.2 + (1.0 - n / 100.0) * 2.8 } else { n })
                };
                if knob(&mut c, r, (t, *pid), &mut v, (prm.min, prm.max, prm.default), label, &shown, &parse, &mut st.typing) {
                    set.push((*pid, v));
                }
            }
            if sel_now == 1 {
                let mut v = get(8);
                c.horizontal(|ui| {
                    ui.label(egui::RichText::new("Snare wires").color(look::text_dim()));
                    if ui.add(egui::Slider::new(&mut v, 0.0..=2.0)).changed() {
                        set.push((8, v));
                    }
                });
            }
            if sel_now == 5 {
                let mut v = get(13);
                c.horizontal(|ui| {
                    ui.label(egui::RichText::new("Hi-hat tone").color(look::text_dim()));
                    if ui.add(egui::Slider::new(&mut v, -1.0..=1.0)).changed() {
                        set.push((13, v));
                    }
                });
            }
            // the mics (miked kits only)
            if multi {
                c.separator();
                let targets: Vec<usize> = match (tab_pieces(sel_now), st.tab) {
                    (Some(ps), 0) => ps.to_vec(),
                    _ => vec![sel_now],
                };
                let first = targets[0] as u32;
                c.horizontal(|ui| {
                    let leak = get(dkd::PIECE_LEAK + first) >= 0.5;
                    if ui.add(egui::Button::selectable(leak, "Leak")).on_hover_text("Bleed of the other pieces into this piece's mic").clicked() {
                        targets.iter().for_each(|p| set.push((dkd::PIECE_LEAK + *p as u32, if leak { 0.0 } else { 1.0 })));
                    }
                    let over = get(dkd::PIECE_OVER + first) >= 0.5;
                    if ui.add(egui::Button::selectable(over, "Overheads")).on_hover_text("The overhead microphones").clicked() {
                        targets.iter().for_each(|p| set.push((dkd::PIECE_OVER + *p as u32, if over { 0.0 } else { 1.0 })));
                    }
                });
                c.horizontal(|ui| {
                    ui.label(egui::RichText::new("Room").color(look::text_dim()));
                    let cur = get(dkd::PIECE_ROOM + first).round() as usize;
                    for (k, n) in ["Off", "A", "B"].iter().enumerate() {
                        if ui.add(egui::Button::selectable(cur == k, *n)).clicked() {
                            targets.iter().for_each(|p| set.push((dkd::PIECE_ROOM + *p as u32, k as f32)));
                        }
                    }
                });
            }
        }
        // ---- the kit's own settings below the stage
        ui.add_space(4.0);
        ui.horizontal_wrapped(|ui| {
            for (pid, label, min, max) in [(1u32, "Volume", -40.0f32, 12.0f32), (18, "Room", 0.0, 1.0), (19, "Velocity Sens.", 0.0, 1.0), (20, "Variation", 0.0, 1.0), (21, "Stereo Width", 0.0, 1.0), (22, "Tune", -12.0, 12.0), (23, "Punch", 0.0, 1.0)] {
                let mut v = get(pid);
                ui.label(egui::RichText::new(label).size(11.0).color(look::text_dim()));
                if ui.add(egui::Slider::new(&mut v, min..=max).show_value(false)).changed() {
                    set.push((pid, v));
                }
            }
        });
        // the disclosure arrow at the lower left: Input Mapping and the extra pieces' gains
        crate::keyswin::extended(ui, egui::Id::unique(("dkd-ext", t)), |ui| {
            use lg_synth::drums::{kit_has_extra, EXTRA_GAIN, INPUT_MAPPING, INPUT_MAPPINGS};
            let cur = get(INPUT_MAPPING).round().max(0.0) as usize;
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new("Input Mapping").size(11.0).color(look::text_dim()));
                egui::ComboBox::from_id_salt(("dkd-mapping", t)).selected_text(INPUT_MAPPINGS.get(cur).copied().unwrap_or("GM")).width(250.0).show_ui(ui, |ui| {
                    for (k, n) in INPUT_MAPPINGS.iter().enumerate() {
                        if ui.selectable_label(k == cur, *n).clicked() && k != cur {
                            set.push((INPUT_MAPPING, k as f32));
                        }
                    }
                });
            });
            for (k, label) in ["Shaker Gain", "Tambourine Gain", "Claps Gain", "Cowbell Gain", "Sticks Gain"].iter().enumerate() {
                let id = EXTRA_GAIN + k as u32;
                let mut v = get(id);
                // (a slider whose sound the kit doesn't have is dimmed: it would do nothing)
                ui.add_enabled_ui(kit_has_extra(kit, k), |ui| {
                    ui.horizontal(|ui| {
                        ui.add_sized(vec2(100.0, 16.0), egui::Label::new(egui::RichText::new(*label).size(11.0).color(look::text_dim())));
                        if ui.add(egui::Slider::new(&mut v, -24.0..=12.0).suffix(" dB")).changed() {
                            set.push((id, v));
                        }
                    });
                });
            }
        });
        if bg.clicked() {
            st.panes = false;
            st.typing = None;
        }
    });
    ctx.data_mut(|d| {
        d.insert_temp(ui_id, st);
        d.insert_temp(view_id, mapping);
    });
    app.inst.rect = resp.map(|r| r.response.rect);
    if !set.is_empty() {
        instwin::checkpoint_once(app, ctx, t, "Drum Kit Setting");
        instwin::set_params(app, t, &set);
        // (choosing a multi-channel kit while compensation isn't All)
        if set.iter().any(|&(id, k)| id == 0 && dkd::is_multichannel(k.round().max(0.0) as u8)) && !app.mix.compensate {
            app.tell(crate::multimic::NOTICE);
        }
    }
    if set_all {
        crate::multimic::set_all(app);
    }
    if let Some(n) = play {
        let engine = app.engine.clone();
        if let Ok(mut e) = engine.lock() {
            e.live(t, n, 110);
        }
        std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(300));
            if let Ok(mut e) = engine.lock() {
                e.live(t, n, 0);
            }
        });
    }
    if !open {
        app.plugin_window = None;
        app.inst.rect = None;
    }
}

/// Damp as a percentage: less decay to the right.
fn damp_percent(x: f32) -> f32 {
    (1.0 - (x - 0.2) / 2.8) * 100.0
}

/// A Tune / Damp / Gain knob: drag up or down to change it, double-click to type a value (Enter
/// accepts, Escape cancels).
#[allow(clippy::too_many_arguments)]
fn knob(ui: &mut egui::Ui, r: Rect, key: (usize, u32), value: &mut f32, range: (f32, f32, f32), label: &str, shown: &dyn Fn(f32) -> String, parse: &dyn Fn(&str) -> Option<f32>, typing: &mut Option<(u32, String)>) -> bool {
    let (min, max, _def) = range;
    let id = egui::Id::unique(("dkd-knob", key.0, key.1));
    let resp = ui.interact(r, id, Sense::click_and_drag());
    let mut changed = false;
    if resp.dragged() && typing.as_ref().map(|t| t.0) != Some(key.1) {
        let fine = ui.input(|i| i.modifiers.shift);
        let dy = -resp.drag_delta().y;
        let step = (max - min) / if fine { 1200.0 } else { 200.0 };
        let nv = (*value + dy * step).clamp(min, max);
        if nv != *value {
            *value = nv;
            changed = true;
        }
    }
    let c = pos2(r.center().x, r.min.y + 32.0);
    if typing.as_ref().map(|t| t.0) != Some(key.1)
        && crate::gesture::command_click(ui, &resp)
        && let Some(pp) = resp.interact_pointer_pos()
    {
        // Command-click on the ring: the value at that point
        *value = crate::gesture::ring_value(c, pp, min, max).clamp(min, max);
        changed = true;
    }
    if typing.as_ref().map(|t| t.0) != Some(key.1) && crate::finescroll::apply(ui, &resp, value, min, max) {
        changed = true;
    }
    if resp.double_clicked() {
        *typing = Some((key.1, shown(*value).split_whitespace().next().unwrap_or("").to_string()));
    }
    let p = ui.painter();
    let frac = if max > min { (*value - min) / (max - min) } else { 0.0 };
    let start = std::f32::consts::PI * (0.5 + 1.0 / 6.0);
    let sweep = std::f32::consts::PI * 5.0 / 3.0;
    p.circle_filled(c, 22.0, Color32::from_gray(if resp.hovered() { 0x3a } else { 0x30 }));
    let arc: Vec<Pos2> = (0..=40).map(|k| {
        let a = start + sweep * frac * k as f32 / 40.0;
        c + vec2(a.cos(), a.sin()) * 19.0
    }).collect();
    p.add(Shape::line(arc, Stroke::new(3.0, look::accent())));
    let a = start + sweep * frac;
    p.line_segment([c + vec2(a.cos(), a.sin()) * 6.0, c + vec2(a.cos(), a.sin()) * 17.0], Stroke::new(2.0, Color32::WHITE));
    p.text(pos2(r.center().x, r.min.y + 70.0), Align2::CENTER_CENTER, label, look::regular(11.0), look::text_dim());
    if typing.as_ref().map(|t| t.0) == Some(key.1) {
        let mut text = typing.as_ref().map(|t| t.1.clone()).unwrap_or_default();
        let te = ui.put(Rect::from_center_size(pos2(r.center().x, r.min.y + 86.0), vec2(r.width() - 4.0, 18.0)), egui::TextEdit::singleline(&mut text).desired_width(r.width() - 8.0));
        te.request_focus();
        if te.lost_focus() {
            if ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                if let Some(v) = parse(&text) {
                    *value = v.clamp(min, max);
                    changed = true;
                }
            }
            *typing = None;
        } else {
            *typing = Some((key.1, text));
        }
    } else {
        p.text(pos2(r.center().x, r.min.y + 86.0), Align2::CENTER_CENTER, shown(*value), look::regular(11.0), look::text());
    }
    changed
}

// ---- the kit in perspective

fn stage_paint(p: &egui::Painter, s: Rect) {
    p.rect_filled(s, 8.0, Color32::from_rgb(0x17, 0x15, 0x1c));
    // the floor: lighter toward the viewer, with perspective lines from a vanishing point
    let horizon = s.min.y + s.height() * 0.2;
    let floor = Rect::from_min_max(pos2(s.min.x, horizon), s.max);
    p.rect_filled(floor, 8.0, Color32::from_rgb(0x24, 0x20, 0x2a));
    let vp = pos2(s.center().x, horizon - s.height() * 0.3);
    for k in 0..=12 {
        let x = s.min.x + s.width() * k as f32 / 12.0;
        let end = pos2(x, s.max.y);
        let t = (horizon - vp.y) / (end.y - vp.y);
        let start = pos2(vp.x + (end.x - vp.x) * t, horizon);
        p.line_segment([start, end], Stroke::new(1.0, Color32::from_rgb(0x2e, 0x29, 0x37)));
    }
    for k in 1..6 {
        let y = horizon + (s.max.y - horizon) * (k as f32 / 6.0).powf(1.7);
        p.line_segment([pos2(s.min.x, y), pos2(s.max.x, y)], Stroke::new(1.0, Color32::from_rgb(0x2a, 0x26, 0x32)));
    }
}

fn ellipse(c: Pos2, rx: f32, ry: f32) -> Vec<Pos2> {
    (0..48).map(|k| {
        let a = std::f32::consts::TAU * k as f32 / 48.0;
        pos2(c.x + rx * a.cos(), c.y + ry * a.sin())
    }).collect()
}

fn piece_rect(i: usize, c: Pos2, rad: f32) -> Rect {
    match i {
        0 => Rect::from_center_size(c, vec2(rad * 2.0, rad * 2.0)),
        6 | 7 | 8 | 5 => Rect::from_center_size(c, vec2(rad * 2.1, rad * 0.9)),
        _ => Rect::from_center_size(c + vec2(0.0, rad * 0.35), vec2(rad * 2.0, rad * 1.7)),
    }
}

fn draw_piece(p: &egui::Painter, i: usize, c: Pos2, rad: f32, hot: bool, selected: bool) {
    let lit = |col: Color32| if hot { look::mix(col, Color32::WHITE, 0.18) } else { col };
    let ring = if selected { Stroke::new(2.5, look::accent()) } else { Stroke::new(1.0, Color32::from_gray(0x55)) };
    // a soft shadow on the floor
    let shadow = |cc: Pos2, rx: f32, ry: f32| p.add(Shape::convex_polygon(ellipse(cc, rx, ry), Color32::from_black_alpha(70), Stroke::NONE));
    match i {
        // the kick, seen head-on: shell depth behind, the front head with its hoop and port
        0 => {
            shadow(c + vec2(0.0, rad * 1.0), rad * 1.1, rad * 0.22);
            p.add(Shape::convex_polygon(ellipse(c + vec2(0.0, -rad * 0.08), rad, rad), lit(Color32::from_rgb(0x6a, 0x2c, 0x2c)), Stroke::NONE));
            p.add(Shape::convex_polygon(ellipse(c, rad * 0.94, rad * 0.94), lit(Color32::from_rgb(0x86, 0x3a, 0x38)), ring));
            p.add(Shape::convex_polygon(ellipse(c, rad * 0.8, rad * 0.8), lit(Color32::from_rgb(0xe9, 0xe3, 0xd6)), Stroke::new(1.0, Color32::from_gray(0x90))));
            p.add(Shape::convex_polygon(ellipse(c + vec2(rad * 0.18, rad * 0.05), rad * 0.16, rad * 0.16), Color32::from_gray(0x2a), Stroke::NONE));
            p.add(Shape::convex_polygon(ellipse(c + vec2(-rad * 0.3, -rad * 0.35), rad * 0.2, rad * 0.1), Color32::from_white_alpha(40), Stroke::NONE));
        }
        // the drums: a shell with its bottom edge, the head as an ellipse on top
        1..=4 | 9 => {
            let ry = rad * 0.4;
            let h = if i == 1 { rad * 0.75 } else { rad * 1.0 };
            let top = c;
            let bot = c + vec2(0.0, h);
            shadow(bot + vec2(0.0, ry * 0.6), rad * 1.05, ry * 0.7);
            let shell = lit(Color32::from_rgb(0x8c, 0x32, 0x30));
            p.rect_filled(Rect::from_min_max(pos2(c.x - rad, top.y), pos2(c.x + rad, bot.y)), 0.0, shell);
            p.add(Shape::convex_polygon(ellipse(bot, rad, ry), look::mix(shell, Color32::BLACK, 0.25), Stroke::NONE));
            // a highlight band down the shell
            p.rect_filled(Rect::from_min_max(pos2(c.x - rad * 0.55, top.y), pos2(c.x - rad * 0.3, bot.y)), 0.0, Color32::from_white_alpha(28));
            p.add(Shape::convex_polygon(ellipse(top, rad, ry), lit(Color32::from_rgb(0xe9, 0xe3, 0xd6)), ring));
            p.add(Shape::convex_polygon(ellipse(top, rad * 0.62, ry * 0.62), Color32::TRANSPARENT, Stroke::new(1.0, Color32::from_gray(0xb8))));
        }
        // the hi-hat: two cymbals one over the other on a stand
        5 => {
            p.line_segment([c, c + vec2(0.0, rad * 2.6)], Stroke::new(2.0, Color32::from_gray(0x70)));
            for (k, dy) in [(0, 0.0f32), (1, -rad * 0.14)] {
                p.add(Shape::convex_polygon(ellipse(c + vec2(0.0, dy), rad, rad * 0.26), lit(Color32::from_rgb(0xc9 - k * 20, 0xa2 - k * 16, 0x4a)), if k == 1 { ring } else { Stroke::new(1.0, Color32::from_gray(0x60)) }));
            }
        }
        // crash and ride cymbals: tilted discs with a bell and a stand
        _ => {
            p.line_segment([c, c + vec2(0.0, rad * 2.4)], Stroke::new(2.0, Color32::from_gray(0x70)));
            let tilt = if i == 6 { -0.1 } else { 0.1 };
            let pts: Vec<Pos2> = ellipse(c, rad, rad * 0.3).into_iter().map(|q| pos2(q.x, q.y + (q.x - c.x) * tilt)).collect();
            p.add(Shape::convex_polygon(pts, lit(Color32::from_rgb(0xd2, 0xaa, 0x4c)), ring));
            p.add(Shape::convex_polygon(ellipse(c, rad * 0.55, rad * 0.16), look::mix(Color32::from_rgb(0xd2, 0xaa, 0x4c), Color32::WHITE, 0.2), Stroke::NONE));
            p.add(Shape::convex_polygon(ellipse(c + vec2(0.0, -rad * 0.03), rad * 0.14, rad * 0.06), Color32::from_rgb(0xf0, 0xd8, 0x90), Stroke::NONE));
        }
    }
}

fn gm_name(n: u8) -> &'static str {
    match n {
        25 => "Snare Center Mute (left hand, Brush Kit)",
        27 => "Snare Center Mute (right hand, Brush Kit)",
        28 => "Brush Circle (left hand, Brush Kit)",
        29 => "Brush Circle (right hand, Brush Kit)",
        33 => "Hi-Hat Semi-Open",
        34 => "Hi-Hat Semi-Open 2",
        35 => "Kick 2",
        36 => "Kick",
        37 => "Side Stick",
        38 => "Snare",
        39 => "Clap",
        40 => "Snare Rimshot",
        41 => "Low Floor Tom",
        42 => "Hi-Hat Closed",
        43 => "High Floor Tom",
        44 => "Hi-Hat Pedal",
        45 => "Low Tom",
        46 => "Hi-Hat Open",
        47 => "Low-Mid Tom",
        48 => "Hi-Mid Tom",
        49 => "Crash 1",
        50 => "High Tom",
        51 => "Ride",
        52 => "China",
        53 => "Ride Bell",
        54 => "Tambourine",
        55 => "Splash",
        56 => "Cowbell",
        57 => "Crash 2",
        59 => "Ride 2",
        60..=87 => "Percussion",
        _ => "Hi-Hat",
    }
}
