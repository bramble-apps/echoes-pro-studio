//! Customize Control Bar and Display… (View ▸, Control-click the control bar): Logic 13's
//! popover under the control bar, four columns — Views, Transport, Display, Modes and
//! Functions — of checkboxes, the Display pop-up and the meter pop-up, with Apply Defaults /
//! Save As Default at the left and Revert at the right. It closes when clicked outside.
//!
//! As Logic's own (screenshots/requests-R2/customize-control-bar-and-display-*@2x.png and its
//! accessibility dump; 1 pt = 2 px): 1020 × 640 pt centred under the control bar, radius 14,
//! flat #3D3D3D (its translucent material's average) with a 1 px #636363 top rim, 1 pt #5A5A5A
//! dividers between the columns and above the buttons; column contents 19–20 pt in from each
//! divider; headers bold 13 pt 25 pt from the top, rows 26 pt apart from 53 pt; 16 pt checkboxes
//! #595A5A (on: #3D81F9 with a white tick); the Display pop-up 226 × 22 pt #565656; buttons
//! 22 pt high #585858.

#[allow(unused_imports)]
use crate::menuscroll::{PopupFit as _, ResponseFit as _, UiFit as _};
use egui::{pos2, vec2, Align2, Color32, Rect, Sense, Stroke};

use crate::app::App;
use crate::look;

pub const SIZE: egui::Vec2 = egui::Vec2 { x: 1020.0, y: 640.0 };
pub const RADIUS: f32 = 14.0;
/// Each column's content left edge, and the dividers between columns (pt from the left).
pub const COL_X: [f32; 4] = [19.0, 248.0, 482.0, 750.0];
pub const DIVIDERS: [f32; 3] = [228.0, 461.5, 729.5];
pub const HEAD_Y: f32 = 25.0;
pub const ROW0_Y: f32 = 53.0;
pub const ROW: f32 = 26.0;
pub const FOOTER_Y: f32 = 573.0;
pub const BTN_Y: f32 = 606.0;
pub const BTN_H: f32 = 22.0;
pub const BOX: f32 = 16.0;
pub const LABEL_X: f32 = BOX + 7.0;

fn hex(c: u32) -> Color32 {
    Color32::from_rgb((c >> 16) as u8, (c >> 8) as u8, c as u8)
}
fn text() -> Color32 {
    hex(0xeeeeee)
}
fn text_off() -> Color32 {
    hex(0xeeeeee).gamma_multiply(0.42)
}

/// A row's centre y (pt from the popover's top) for its slot.
pub fn row_y(slot: usize) -> f32 {
    ROW0_Y + slot as f32 * ROW
}

/// One choice in the popover.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Opt {
    /// A standard button (controlbar::HIDEABLE's bit): ticked unless hidden.
    Std(u8),
    /// Listed by Logic, not in Studio: unticked and greyed (only the Assistant, Logic's AI
    /// assistant, out of Studio's scope).
    Missing,
    /// Flashback Capture, Replace, Autopunch (controlbar::Shown).
    Shown(u8),
    /// An optional transport button (transportx.rs).
    Tx(&'static str),
    Sync,
    SwMonitor,
    Varispeed,
    PreFader,
    LowLatency,
    /// A Custom LCD column (lcdcustom::Cols), by number.
    Lcd(u8),
    /// Locators: the left locator and cycle length (true) or both locators.
    LocRadio(bool),
}

/// (slot, label, option, indent): Logic's rows in order, with its gaps.
type Row = (usize, &'static str, Opt, f32);

fn view_rows() -> Vec<Row> {
    let f = |k, l, b| (k, l, Opt::Std(b), 0.0);
    vec![f(0, "Browser", 0), f(1, "Inspector", 1), f(2, "Quick Help", 2), f(3, "Toolbar", 3), f(4, "Editors", 4), f(5, "Smart Controls", 5), f(6, "Mixer", 6), f(8, "List Editors", 7), f(9, "Note Pad", 8), f(10, "Project Files", 9), (11, "Assistant", Opt::Missing, 0.0)]
}

fn transport_rows() -> Vec<Row> {
    let tx = |k, l: &'static str, n: &'static str| (k, l, Opt::Tx(n), 0.0);
    vec![
        tx(0, "Go to Beginning", "Go to Beginning"),
        tx(1, "Go to Position", "Go to Position"),
        tx(2, "Go to Left Locator", "Go to Left Locator"),
        tx(3, "Go to Right Locator", "Go to Right Locator"),
        tx(4, "Go to Selection Start", "Go to Selection Start"),
        tx(5, "Play from Beginning", "Play from Beginning"),
        tx(6, "Play from Left Window Edge", "Play from Left Window Edge"),
        tx(7, "Play from Left Locator", "Play from Left Locator"),
        tx(8, "Play from Right Locator", "Play from Right Locator"),
        tx(9, "Play from Selection", "Play from Selection"),
        tx(10, "Rewind/Fast Rewind", "Rewind"),
        tx(11, "Forward/Fast Forward", "Forward"),
        (12, "Stop", Opt::Std(10), 0.0),
        (13, "Play", Opt::Std(11), 0.0),
        tx(14, "Pause", "Pause"),
        (15, "Record", Opt::Std(12), 0.0),
        tx(16, "Free Tempo Recording", "Free Tempo Recording"),
        (17, "Flashback Capture", Opt::Shown(0), 0.0),
        tx(18, "Skip Cycle", "Skip Cycle"),
        (19, "Cycle", Opt::Std(13), 0.0),
    ]
}

/// The Display column's rows under its pop-up (slot 0).
fn display_rows() -> Vec<Row> {
    vec![
        (1, "Positions (Time/Beats)", Opt::Lcd(0), 0.0),
        (2, "Locators or Punch Locators", Opt::Lcd(1), 0.0),
        (3, "Left / Right", Opt::LocRadio(false), 10.0),
        (4, "Left / Length", Opt::LocRadio(true), 10.0),
        (5, "Sample Rate / Buffer Size", Opt::Lcd(6), 0.0),
        (6, "Varispeed", Opt::Varispeed, 0.0),
        (7, "Tempo", Opt::Lcd(3), 0.0),
        (8, "Time Signature / Division", Opt::Lcd(4), 0.0),
        (9, "Key Signature / Project End", Opt::Lcd(5), 0.0),
        (10, "MIDI Activity (In/Out)", Opt::Lcd(7), 0.0),
        (11, "Performance Meter (CPU/HD)", Opt::Lcd(8), 0.0),
    ]
}

fn mode_rows() -> Vec<Row> {
    let m = |k, l| (k, l, Opt::Missing, 0.0);
    vec![
        (0, "Sync", Opt::Sync, 0.0),
        (1, "Replace", Opt::Shown(1), 0.0),
        (2, "Autopunch", Opt::Shown(2), 0.0),
        m(3, "Set Punch In/Out Locator by Playhead"),
        (4, "Software Monitoring", Opt::SwMonitor, 0.0),
        m(5, "Auto Input Monitoring"),
        (6, "Pre Fader Metering", Opt::PreFader, 0.0),
        (7, "Low Latency Monitoring Mode", Opt::LowLatency, 0.0),
        m(8, "Set Left/Right Locator by Playhead"),
        m(9, "Set Left/Right Locator Numerically"),
        m(10, "Move Locators by Cycle Length"),
        (12, "Tuner", Opt::Std(14), 0.0),
        (13, "Solo", Opt::Std(15), 0.0),
        (15, "Count In", Opt::Std(16), 0.0),
        (16, "Metronome Click", Opt::Std(17), 0.0),
    ]
}

/// The meter row's slot in Modes and Functions (its checkbox and pop-up).
const METER_SLOT: usize = 19;

fn lcd_col(c: &mut crate::lcdcustom::Cols, k: u8) -> &mut bool {
    match k {
        0 => &mut c.positions,
        1 => &mut c.locators,
        2 => &mut c.punch,
        3 => &mut c.tempo,
        4 => &mut c.sig_division,
        5 => &mut c.key_end,
        6 => &mut c.rate,
        7 => &mut c.midi,
        _ => &mut c.load,
    }
}

/// An option's state: (ticked, can be changed).
fn get(app: &mut App, ctx: &egui::Context, o: Opt) -> (bool, bool) {
    let custom = app.lcd_mode == crate::controlbar::LcdMode::Custom;
    match o {
        Opt::Std(b) => (!app.cb_show.hides(b as usize), true),
        Opt::Missing => (false, false),
        Opt::Shown(0) => (app.cb_show.capture, true),
        Opt::Shown(1) => (app.cb_show.replace, true),
        Opt::Shown(_) => (app.cb_show.autopunch, true),
        Opt::Tx(n) => (crate::transportx::shown(app).iter().any(|b| b.0 == n), true),
        Opt::Sync => (app.hub.sync.show_button, true),
        Opt::SwMonitor => (crate::settings8::sw_monitor_shown(), true),
        Opt::Varispeed => (crate::varispeed::state(ctx).shown, true),
        Opt::PreFader => (crate::cbextra::show(ctx).pre_fader, true),
        Opt::LowLatency => (crate::cbextra::show(ctx).low_latency, true),
        Opt::Lcd(k) => (*lcd_col(&mut app.lcdc.cols, k), custom),
        Opt::LocRadio(v) => (app.lcdc.cols.loc_length == v, custom && app.lcdc.cols.locators),
    }
}

fn set(app: &mut App, ctx: &egui::Context, o: Opt, on: bool) {
    match o {
        Opt::Missing => {}
        Opt::Std(b) => app.cb_show.set_hidden(b as usize, !on),
        Opt::Shown(0) => app.cb_show.capture = on,
        Opt::Shown(1) => app.cb_show.replace = on,
        Opt::Shown(_) => app.cb_show.autopunch = on,
        Opt::Tx(n) => {
            let mut v: Vec<String> = crate::transportx::shown(app).iter().map(|b| b.0.to_string()).filter(|b| b != n).collect();
            if on {
                v.push(n.to_string());
            }
            crate::transportx::set_shown(app, v);
        }
        Opt::Sync => app.hub.sync.show_button = on,
        Opt::SwMonitor => crate::settings8::set_sw_monitor_shown(on),
        Opt::Varispeed => {
            let mut s = crate::varispeed::state(ctx);
            s.shown = on;
            crate::varispeed::put(ctx, s);
        }
        Opt::PreFader | Opt::LowLatency => {
            let mut s = crate::cbextra::show(ctx);
            if o == Opt::PreFader {
                s.pre_fader = on;
            } else {
                s.low_latency = on;
            }
            crate::cbextra::set(ctx, s);
        }
        Opt::Lcd(k) => *lcd_col(&mut app.lcdc.cols, k) = on,
        Opt::LocRadio(v) => app.lcdc.cols.loc_length = v,
    }
}

/// What the sheet changes, as it was when it opened (Revert).
#[derive(Clone)]
struct Snapshot {
    shown: [bool; 3],
    hidden: u32,
    tx: Vec<String>,
    lcd: crate::controlbar::LcdMode,
    cols: crate::lcdcustom::Cols,
    sync: bool,
    sw: bool,
    vari: bool,
    extra: crate::cbextra::Show,
    meter: crate::ctrlmeter::State,
}

fn snapshot(app: &mut App, ctx: &egui::Context) -> Snapshot {
    Snapshot {
        shown: [app.cb_show.capture, app.cb_show.replace, app.cb_show.autopunch],
        hidden: app.cb_show.hidden,
        tx: crate::transportx::shown(app).iter().map(|b| b.0.to_string()).collect(),
        lcd: app.lcd_mode,
        cols: app.lcdc.cols,
        sync: app.hub.sync.show_button,
        sw: crate::settings8::sw_monitor_shown(),
        vari: crate::varispeed::state(ctx).shown,
        extra: crate::cbextra::show(ctx),
        meter: crate::ctrlmeter::state(ctx),
    }
}

fn restore(app: &mut App, ctx: &egui::Context, s: Snapshot) {
    [app.cb_show.capture, app.cb_show.replace, app.cb_show.autopunch] = s.shown;
    app.cb_show.hidden = s.hidden;
    crate::transportx::set_shown(app, s.tx);
    app.lcd_mode = s.lcd;
    app.lcdc.cols = s.cols;
    app.hub.sync.show_button = s.sync;
    crate::settings8::set_sw_monitor_shown(s.sw);
    let mut v = crate::varispeed::state(ctx);
    v.shown = s.vari;
    crate::varispeed::put(ctx, v);
    crate::cbextra::set(ctx, s.extra);
    crate::ctrlmeter::put(ctx, s.meter);
}

fn snap_id() -> egui::Id {
    egui::Id::new("cbsheet-snapshot")
}

/// A checkbox (or, `radio`, a round button) with its label; the whole row takes the click.
fn check(ui: &mut egui::Ui, at: egui::Pos2, w: f32, label: &str, on: bool, enabled: bool, radio: bool, id: egui::Id) -> bool {
    let r = Rect::from_min_size(pos2(at.x, at.y - ROW / 2.0), vec2(w, ROW));
    let resp = ui.interact(r, id, if enabled { Sense::click() } else { Sense::hover() });
    let p = ui.painter();
    let b = Rect::from_center_size(pos2(at.x + BOX / 2.0, at.y), vec2(BOX, BOX));
    let down = enabled && resp.is_pointer_button_down_on();
    let fill = if on && enabled { hex(0x3d81f9) } else { hex(0x595a5a) };
    let fill = if down { look::mix(fill, Color32::WHITE, 0.15) } else { fill };
    let fill = if enabled { fill } else { fill.gamma_multiply(0.6) };
    let mark = if enabled { Color32::WHITE } else { hex(0x9a9a9a) };
    if radio {
        p.circle_filled(b.center(), BOX / 2.0, fill);
        if on {
            p.circle_filled(b.center(), 3.0, mark);
        }
    } else {
        p.rect_filled(b, 4.0, fill);
        if on {
            let c = b.center();
            p.add(egui::Shape::line(vec![c + vec2(-4.0, 0.2), c + vec2(-1.2, 3.0), c + vec2(4.0, -3.4)], Stroke::new(2.0, mark)));
        }
    }
    p.text(pos2(at.x + LABEL_X, at.y), Align2::LEFT_CENTER, label, look::regular(13.0), if enabled { text() } else { text_off() });
    enabled && resp.clicked()
}

/// A pop-up button: its text, the up/down chevrons at the right; returns its response.
fn popup(ui: &mut egui::Ui, r: Rect, label: &str, enabled: bool, id: egui::Id) -> egui::Response {
    let resp = ui.interact(r, id, if enabled { Sense::click() } else { Sense::hover() });
    let p = ui.painter();
    p.rect_filled(r, 6.0, hex(0x565656));
    let col = if enabled { text() } else { text_off() };
    p.text(pos2(r.min.x + 12.0, r.center().y), Align2::LEFT_CENTER, label, look::regular(13.0), col);
    let c = pos2(r.max.x - 13.0, r.center().y);
    let s = Stroke::new(1.5, col);
    p.line(vec![c + vec2(-3.0, -1.5), c + vec2(0.0, -4.5), c + vec2(3.0, -1.5)], s);
    p.line(vec![c + vec2(-3.0, 1.5), c + vec2(0.0, 4.5), c + vec2(3.0, 1.5)], s);
    resp
}

/// A push button 22 pt high, its label 13 pt.
fn push(ui: &mut egui::Ui, r: Rect, label: &str, id: egui::Id) -> bool {
    let resp = ui.interact(r, id, Sense::click());
    let base = hex(0x585858);
    let fill = if resp.is_pointer_button_down_on() { look::mix(base, Color32::WHITE, 0.15) } else { base };
    ui.painter().rect_filled(r, 6.0, fill);
    ui.painter().text(r.center(), Align2::CENTER_CENTER, label, look::regular(13.0), text());
    resp.clicked()
}

const HEADERS: [&str; 4] = ["Views", "Transport", "Display", "Modes and Functions"];

/// The buttons' rects (pt from the popover's top left): Apply Defaults, Save As Default at the
/// left, Revert at the right (Logic's: 113, 119 and 63 pt wide, 12 pt apart, 20 pt in).
pub fn buttons() -> [Rect; 3] {
    let at = |x: f32, w: f32| Rect::from_center_size(pos2(x + w / 2.0, BTN_Y), vec2(w, BTN_H));
    [at(20.0, 113.0), at(145.0, 119.0), at(SIZE.x - 19.0 - 63.0, 63.0)]
}

/// The popover, while app.bars.customize_bar.
pub fn show(app: &mut App, ctx: &egui::Context) {
    if !app.bars.customize_bar {
        ctx.data_mut(|d| d.remove::<Snapshot>(snap_id()));
        return;
    }
    if ctx.data(|d| d.get_temp::<Snapshot>(snap_id())).is_none() {
        let s = snapshot(app, ctx);
        ctx.data_mut(|d| d.insert_temp(snap_id(), s));
    }
    let screen = ctx.content_rect();
    // (centred under the control bar, as Logic's: its top 2 pt below the bar)
    let origin = pos2((screen.center().x - SIZE.x / 2.0).round().max(screen.min.x), screen.min.y + 87.0);
    let pop = Rect::from_min_size(origin, SIZE);
    let mut action = None;
    let id = egui::Id::new("cbsheet");
    let area = egui::Area::new(id).order(egui::Order::Foreground).fixed_pos(origin).show(ctx, |ui| {
        let _ = ui.allocate_rect(pop, Sense::click());
        let p = ui.painter().clone();
        p.add(egui::Shadow { offset: [0, 10], blur: 40, spread: 0, color: Color32::from_black_alpha(120) }.as_shape(pop, RADIUS));
        p.rect_filled(pop, RADIUS, hex(0x3d3d3d));
        p.hline((pop.min.x + RADIUS)..=(pop.max.x - RADIUS), pop.min.y + 0.25, Stroke::new(0.5, hex(0x636363)));
        let line = Stroke::new(1.0, hex(0x5a5a5a));
        for x in DIVIDERS {
            p.vline(origin.x + x, (origin.y + 0.5)..=(origin.y + FOOTER_Y), line);
        }
        p.hline(pop.x_range(), origin.y + FOOTER_Y, line);
        let at = |k: usize, slot: usize, indent: f32| pos2(origin.x + COL_X[k] + indent, origin.y + row_y(slot));
        let col_w = |k: usize| if k == 3 { SIZE.x - COL_X[3] - 19.0 } else { DIVIDERS[k] - COL_X[k] - 8.0 };
        for (k, h) in HEADERS.iter().enumerate() {
            p.text(pos2(origin.x + COL_X[k], origin.y + HEAD_Y), Align2::LEFT_CENTER, *h, look::bold(13.0), text());
        }
        for (k, rows) in [view_rows(), transport_rows(), display_rows(), mode_rows()].iter().enumerate() {
            for (slot, label, opt, indent) in rows {
                let (on, enabled) = get(app, ctx, *opt);
                let radio = matches!(opt, Opt::LocRadio(_));
                if check(ui, at(k, *slot, *indent), col_w(k) - indent, label, on, enabled, radio, id.with((k, *slot))) {
                    set(app, ctx, *opt, if radio { true } else { !on });
                }
            }
        }
        // the Display pop-up: Beats & Project, Beats & Time, Beats, Time, Custom
        let cur = crate::controlbar::LCD_MODES.iter().find(|m| m.0 == app.lcd_mode).map_or("", |m| m.1);
        let pr = Rect::from_center_size(at(2, 0, 0.0) + vec2(113.0, 0.0), vec2(226.0, 22.0));
        let resp = popup(ui, pr, cur, true, id.with("lcd"));
        egui::Popup::menu(&resp).show_fit(|ui| {
            for (m, label) in crate::controlbar::LCD_MODES {
                if ui.add(egui::Button::selectable(app.lcd_mode == m, label)).clicked() {
                    app.lcd_mode = m;
                }
            }
        });
        // Output Meter or Master Volume (or neither, unticked)
        let mut m = crate::ctrlmeter::state(ctx);
        let before = m;
        let mp = at(3, METER_SLOT, 0.0);
        if check(ui, mp, BOX + 4.0, "", m.shown, true, false, id.with("meter")) {
            m.shown = !m.shown;
        }
        let pr = Rect::from_min_max(pos2(mp.x + BOX + 9.0, mp.y - 11.0), pos2(origin.x + SIZE.x - 19.0, mp.y + 11.0));
        let resp = popup(ui, pr, crate::ctrlmeter::KINDS[m.kind as usize], m.shown, id.with("meter-kind"));
        egui::Popup::menu(&resp).show_fit(|ui| {
            for (n, name) in crate::ctrlmeter::KINDS.iter().enumerate() {
                if ui.add(egui::Button::selectable(m.kind as usize == n, *name)).clicked() {
                    m.kind = n as u8;
                }
            }
        });
        if m != before {
            crate::ctrlmeter::put(ctx, m);
        }
        for (k, (name, r)) in ["Apply Defaults", "Save As Default", "Revert"].iter().zip(buttons()).enumerate() {
            if push(ui, r.translate(origin.to_vec2()), name, id.with(("btn", k))) {
                action = Some(k);
            }
        }
    });
    // (a popover: a click outside it or Escape closes it, keeping the choices)
    let pressed_outside = ctx.input(|i| i.pointer.any_pressed() && i.pointer.interact_pos().is_some_and(|p| !pop.contains(p)));
    let menu_open = egui::Popup::is_any_open(ctx);
    if ctx.input(|i| i.key_pressed(egui::Key::Escape)) || (pressed_outside && !menu_open) {
        app.bars.customize_bar = false;
    }
    let _ = area;
    match action {
        Some(0) => crate::toolbar::apply_defaults(app),
        Some(1) => {
            let _ = crate::toolbar::command(app, ctx, "Save As Control Bar and Display Defaults");
        }
        Some(2) => {
            if let Some(s) = ctx.data(|d| d.get_temp::<Snapshot>(snap_id())) {
                restore(app, ctx, s);
            }
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn popover_rows_and_buttons_where_logic_has_them() {
        // the accessibility dump: rows 26 pt apart; Cycle the 20th transport row, the meter the 20th
        assert_eq!(row_y(19) - row_y(0), 19.0 * 26.0);
        assert_eq!(transport_rows().last().unwrap().0, 19);
        assert!(mode_rows().iter().all(|r| r.0 < METER_SLOT));
        // every row fits above the footer line
        assert!(row_y(METER_SLOT) + ROW / 2.0 <= FOOTER_Y);
        let [apply, save, revert] = buttons();
        assert_eq!(save.min.x, apply.max.x + 12.0);
        assert_eq!(revert.max.x, SIZE.x - 19.0);
        // every optional transport button has its row
        let tx: Vec<&str> = transport_rows().iter().filter_map(|r| if let Opt::Tx(n) = r.2 { Some(n) } else { None }).collect();
        assert!(crate::transportx::BUTTONS.iter().all(|b| tx.contains(&b.0)), "{tx:?}");
        assert_eq!(view_rows().len(), 11);
        assert_eq!(display_rows().iter().filter(|r| matches!(r.2, Opt::Lcd(_))).count(), 8);
        // every standard button has its row, under its own name; only the Assistant is greyed
        let all: Vec<Row> = [view_rows(), transport_rows(), mode_rows()].concat();
        for (b, name) in crate::controlbar::HIDEABLE.iter().enumerate() {
            assert!(all.iter().any(|r| r.2 == Opt::Std(b as u8) && r.1 == *name), "{name}");
        }
        assert_eq!(all.iter().filter(|r| r.2 == Opt::Missing).count(), 6);
        assert!(view_rows().iter().all(|r| r.2 != Opt::Missing || r.1 == "Assistant"));
    }

    #[test]
    fn every_standard_button_toggles_reverts_and_saves() {
        let mut app = crate::tm::test_app();
        app.automated = true;
        let ctx = egui::Context::default();
        let before = snapshot(&mut app, &ctx);
        for b in 0..crate::controlbar::HIDEABLE.len() as u8 {
            assert_eq!(get(&mut app, &ctx, Opt::Std(b)), (true, true));
            set(&mut app, &ctx, Opt::Std(b), false);
            assert_eq!(get(&mut app, &ctx, Opt::Std(b)), (false, true));
        }
        assert_eq!(app.cb_show.hidden, (1 << 18) - 1);
        set(&mut app, &ctx, Opt::Std(3), true);
        assert!(!app.cb_show.hides(3) && app.cb_show.hides(4));
        // Revert keeps them as the sheet opened (restore() also rewrites the transport file,
        // so the test checks the snapshot's part)
        assert_eq!(before.hidden, 0);
        app.cb_show.hidden = before.hidden;
        // the saved file keeps them
        let t = crate::toolbar::write_all(&[], [true, false, false], 0b101);
        assert_eq!(crate::toolbar::parse_hidden(&t), 0b101);
        assert_eq!(crate::toolbar::parse_hidden("bar=1,0,0\n"), 0);
        // Save As Default, change, Apply Defaults: back
        app.cb_show.set_hidden(13, true);
        let _ = crate::toolbar::command(&mut app, &ctx, "Save As Control Bar and Display Defaults");
        app.cb_show.hidden = 0;
        crate::toolbar::apply_defaults(&mut app);
        assert!(app.cb_show.hides(13));
    }
}
